//! The automatic CSV, with the session and the recorder in the order in which
//! the meter task runs them.
#![cfg(all(feature = "instruments", not(feature = "charging-logs")))]
use firmware_core::{
    charging_log::{SECTOR, SECTORS},
    csv_lite::{CLOSE_AT, CLOSED, Disk, Recorder, Sectors, Status, interrupted},
    lab::{AutoCsv, Config, Session},
    power_history::{GraphTrace, Sample},
    settings::{CsvInterval, Settings},
};

type Flash = [[u8; SECTOR]; SECTORS];

fn slices(flash: &Flash) -> Sectors<'_> {
    flash.each_ref().map(|sector| sector.as_slice())
}

struct Meter {
    session: Session,
    auto: AutoCsv,
    recorder: Recorder,
    flash: Flash,
    ms: u64,
    cfg: Config,
    /// When a recording was started or stopped without a key.
    toggles: Vec<u64>,
}

impl Meter {
    fn new(auto_csv: bool) -> Self {
        Self {
            session: Session::default(),
            auto: AutoCsv::default(),
            recorder: Recorder::default(),
            flash: [[255; SECTOR]; SECTORS],
            ms: 1000,
            cfg: Config {
                auto_csv,
                ..Config::default()
            },
            toggles: Vec::new(),
        }
    }

    fn toggle(&mut self) {
        let every = CsvInterval::default();
        self.recorder.toggle(self.ms, every, slices(&self.flash));
    }

    /// The power goes and returns: only the flash is left.
    fn cut(&mut self) {
        self.session = Session::default();
        self.auto = AutoCsv::default();
        self.recorder = Recorder::default();
        self.ms = 1000;
    }

    fn waiting(&self) -> bool {
        self.recorder.status == Status::Idle && interrupted(slices(&self.flash)).is_some()
    }

    fn recording(&self) -> bool {
        self.recorder.status == Status::Recording
    }

    /// `None` for a sensor that does not answer.
    fn run(&mut self, seconds: u64, ma: Option<u16>) {
        for _ in 0..seconds * 10 {
            self.ms += 100;
            if let Some(ma) = ma {
                let flash = &mut self.flash;
                self.recorder
                    .sample(self.ms, 5000, ma.into(), |sector, at, words| {
                        let slot = &mut flash[sector][at..at + 8];
                        slot[..4].copy_from_slice(&words[0].to_le_bytes());
                        slot[4..].copy_from_slice(&words[1].to_le_bytes());
                        true
                    });
            }
            if ma.is_some()
                && matches!(self.recorder.status, Status::Saved | Status::Full)
                && let Some(i) = interrupted(slices(&self.flash))
            {
                self.flash[i][CLOSE_AT..].copy_from_slice(&CLOSED.to_le_bytes());
            }
            let sample = ma.map(|ma| Sample {
                mv: 5000,
                ma,
                mw: u32::from(ma) * 5,
            });
            self.session.sample(self.ms, sample, self.cfg, false);
            let recording = self.recording();
            let waiting = self.waiting();
            if self.auto.step(
                self.ms,
                ma,
                self.session.armed,
                recording,
                waiting,
                self.cfg,
            ) {
                self.toggle();
                self.toggles.push(self.ms);
            }
        }
    }

    fn rows(&self) -> Vec<(u32, u32)> {
        let disk = Disk::new(slices(&self.flash));
        disk.curve(GraphTrace::Current).collect()
    }
}

#[test]
fn a_charge_is_recorded_from_its_start_to_its_end() {
    let mut meter = Meter::new(true);
    meter.run(30, Some(0));
    assert!(!meter.recording());
    meter.run(4, Some(2000));
    assert!(!meter.recording());
    meter.run(596, Some(2000));
    assert!(meter.recording());
    // A pause shorter than the wait does not end it.
    meter.run(50, Some(5));
    meter.run(100, Some(1500));
    assert!(meter.recording());
    meter.run(59, Some(5));
    assert!(meter.recording());
    meter.run(3, Some(5));
    assert!(meter.recorder.status == Status::Saved);
    assert_eq!(meter.toggles.len(), 2);

    let rows = meter.rows();
    assert_eq!(rows[0], (0, 2000));
    let (seconds, last) = *rows.last().unwrap();
    // All but the first 5 s, up to the end of the wait.
    assert!((803..=806).contains(&seconds) && last == 5, "{seconds}");

    // Nothing more happens without a load.
    meter.run(600, Some(0));
    assert_eq!(meter.toggles.len(), 2);
}

#[test]
fn off_by_default_and_nothing_starts() {
    assert!(!Config::default().auto_csv);
    let mut meter = Meter::new(false);
    meter.run(60, Some(2000));
    meter.run(120, Some(0));
    assert!(meter.toggles.is_empty() && meter.recorder.status == Status::Idle);
    // Turned on under a load, it starts at once.
    meter.run(60, Some(2000));
    meter.cfg.auto_csv = true;
    meter.run(1, Some(2000));
    assert!(meter.recording());
}

#[test]
fn a_saved_recording_is_never_replaced() {
    let mut meter = Meter::new(true);
    meter.run(60, Some(2000));
    meter.run(90, Some(0));
    let (rows, flash) = (meter.rows(), meter.flash);
    // The next load asks once, and the recorder answers that one is saved.
    meter.run(300, Some(900));
    assert_eq!(meter.toggles.len(), 3);
    assert!(meter.recorder.status == Status::Saved);
    assert!(meter.flash == flash && meter.rows() == rows);
}

#[test]
fn keys_keep_the_last_word() {
    // Started by hand: neither a load nor its end touches it.
    let mut meter = Meter::new(true);
    meter.toggle();
    meter.run(60, Some(2000));
    meter.run(300, Some(0));
    assert!(meter.recording() && meter.toggles.is_empty());

    // Stopped by hand: it stays stopped for this load.
    let mut meter = Meter::new(true);
    meter.run(60, Some(2000));
    meter.toggle();
    meter.run(600, Some(2000));
    meter.run(300, Some(0));
    assert!(meter.recorder.status == Status::Saved);
    assert_eq!(meter.toggles.len(), 1);

    // Turned off while it records: only a key stops it now.
    let mut meter = Meter::new(true);
    meter.run(60, Some(2000));
    meter.cfg.auto_csv = false;
    meter.run(300, Some(0));
    assert!(meter.recording());
}

#[test]
fn a_cleared_session_does_not_leave_it_running() {
    let mut meter = Meter::new(true);
    meter.run(60, Some(2000));
    meter.run(20, Some(0));
    meter.session = Session::default();
    meter.run(41, Some(0));
    assert!(meter.recorder.status == Status::Saved);

    // Cleared under load, the same recording goes on to its end.
    let mut meter = Meter::new(true);
    meter.run(60, Some(2000));
    meter.session = Session::default();
    meter.run(60, Some(2000));
    assert!(meter.recording());
    meter.run(61, Some(0));
    assert!(meter.recorder.status == Status::Saved);
    assert_eq!(meter.toggles.len(), 2);
}

#[test]
fn missing_readings_are_no_end_of_charge() {
    let mut meter = Meter::new(true);
    meter.run(60, Some(2000));
    meter.run(50, Some(0));
    meter.run(5, None);
    meter.run(50, Some(0));
    assert!(meter.recording());
    // The task may stand still for a while too.
    meter.ms += 5000;
    meter.run(59, Some(0));
    assert!(meter.recording());
    meter.run(2, Some(0));
    assert!(meter.recorder.status == Status::Saved);
}

#[test]
fn a_charge_goes_on_after_a_cut_until_its_end() {
    let mut meter = Meter::new(true);
    meter.run(65, Some(2000));
    let before = meter.rows();
    meter.cut();
    // Without a load, or with less than an end of charge, it waits.
    meter.run(100, Some(0));
    meter.run(100, Some(29));
    meter.run(3, None);
    assert!(meter.waiting() && meter.rows() == before);
    // With the first current, not after the 5 s of a new one.
    meter.run(1, Some(1500));
    assert!(meter.recording());
    meter.run(29, Some(1500));
    meter.cut();
    meter.run(30, Some(900));
    assert!(meter.recording());
    meter.run(61, Some(5));
    assert!(meter.recorder.status == Status::Saved);
    let rows = meter.rows();
    assert_eq!(rows[..before.len()], before);
    assert!(rows.windows(2).all(|pair| pair[1].0 == pair[0].0 + 3));
    for ma in [2000, 1500, 900, 5] {
        assert!(rows.iter().any(|row| row.1 == ma), "{ma}");
    }
    // It ended by itself, so another start leaves it alone.
    let flash = meter.flash;
    meter.cut();
    meter.run(100, Some(2000));
    assert!(meter.recorder.status == Status::Saved && meter.flash == flash);
}

#[test]
fn one_started_by_hand_goes_on_without_auto_until_a_key() {
    let mut meter = Meter::new(false);
    // Whatever the end of charge, even without one.
    meter.cfg.end = 0;
    meter.toggle();
    meter.run(30, Some(2000));
    meter.cut();
    meter.run(30, Some(9));
    assert!(meter.waiting());
    meter.run(30, Some(10));
    meter.run(300, Some(0));
    assert!(meter.recording());
    meter.toggle();
    assert!(meter.recorder.status == Status::Saved);
    meter.run(1, Some(0));
    meter.cut();
    meter.run(30, Some(2000));
    assert!(!meter.recording() && !meter.waiting());

    // The key goes on with it too, without a load.
    let mut meter = Meter::new(false);
    meter.toggle();
    meter.run(30, Some(2000));
    meter.cut();
    meter.toggle();
    meter.run(30, Some(0));
    assert!(meter.recording() && meter.rows().last().unwrap().1 == 0);
}

#[test]
fn it_needs_an_end_of_charge_to_look_for() {
    let mut meter = Meter::new(true);
    meter.cfg.end = 0;
    meter.run(60, Some(2000));
    assert!(meter.toggles.is_empty());
}

#[test]
fn the_choice_follows_the_intervals_and_keeps_its_record() {
    let mut settings = Settings::default();
    let mut seen = Vec::new();
    for _ in 0..2 * CsvInterval::ALL.len() {
        seen.push((settings.csv_interval, settings.lab.auto_csv));
        let before = settings;
        settings.step_csv_interval(true);
        let mut back = settings;
        back.step_csv_interval(false);
        assert_eq!(back, before);
    }
    assert_eq!(settings, Settings::default());
    seen.sort_by_key(|(every, auto)| (*auto, *every as u8));
    let expected: Vec<_> = [false, true]
        .into_iter()
        .flat_map(|auto| CsvInterval::ALL.map(|every| (every, auto)))
        .collect();
    assert_eq!(seen, expected);

    for auto_csv in [false, true] {
        let cfg = Config {
            auto_csv,
            ..Config::default()
        };
        let word = cfg.auto_record();
        assert_eq!(Config::read_auto(word), Some(auto_csv));
        assert_eq!(Config::read(word), None);
        assert_eq!(CsvInterval::read(word), None);
        assert_eq!(Settings::decode(word), None);
        assert_eq!(Config::read_auto(cfg.record()), None);
    }
    for word in [0x6100_0002, 0x6101_0001, 0x6000_0001, 0, u32::MAX] {
        assert_eq!(Config::read_auto(word), None);
    }
}
