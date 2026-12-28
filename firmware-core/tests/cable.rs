//! The resistance before the meter, from how far the voltage falls with the load.
#![cfg(all(feature = "instruments", not(feature = "charging-logs")))]
use firmware_core::{
    buttons::{BACK, DEFAULT_THRESHOLD, Input, LEFT, Navigation, OK, POLL_MS, Page, Tab},
    lab::{Config, Limits, Panel, Session},
    power_history::Sample,
    settings::Settings,
};

/// What the charger gives without a load, and the mOhm up to the meter.
struct Supply {
    mv: f64,
    mohm: f64,
}

struct Meter {
    session: Session,
    ms: u64,
    noise: u32,
}

impl Meter {
    fn new() -> Self {
        Self {
            session: Session::default(),
            ms: 1000,
            noise: 1,
        }
    }
    /// A steady reading every 141 ms, up to 2 mV off either way.
    fn read(&mut self, supply: &Supply, ma: u16) {
        self.noise = self.noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let noise = f64::from(self.noise >> 16 & 0x7fff) / 32767.0 * 4.0 - 2.0;
        let mv = (supply.mv - supply.mohm * f64::from(ma) / 1000.0 + noise).round() as u16;
        self.take(mv, ma);
    }
    fn take(&mut self, mv: u16, ma: u16) {
        self.ms += 141;
        let sample = Sample {
            mv,
            ma,
            mw: u32::from(mv) * u32::from(ma) / 1000,
        };
        self.session
            .sample(self.ms, Some(sample), Config::default(), false);
    }
    /// A phone: nothing for 2 s, up to `top` mA within 3 s, and 10 s there.
    fn plug(&mut self, supply: &Supply, top: u16) {
        for i in 0..100u32 {
            let rising = i.saturating_sub(14).min(20);
            self.read(supply, (u32::from(top) * rising / 20) as u16);
        }
    }
    fn mohm(&self) -> Option<u16> {
        self.session.cable.mohm()
    }
}

#[test]
fn a_load_that_arrives_gives_the_resistance_of_good_and_bad_cables() {
    for mohm in [40.0, 104.0, 250.0, 700.0, 1500.0] {
        for (mv, top) in [(5150.0, 1000), (9040.0, 2160), (20_100.0, 3250)] {
            let mut meter = Meter::new();
            meter.plug(&Supply { mv, mohm }, top);
            let (found, fit) = meter.session.cable.fit().unwrap();
            assert!(
                (f64::from(found) - mohm).abs() <= 3.0,
                "{found} for {mohm} at {top} mA"
            );
            assert!(fit > 980, "{fit}");
            assert_eq!(meter.mohm(), Some(found));
            assert_eq!(meter.session.cable.load, [0, top]);
        }
    }
}

#[test]
fn a_charge_that_ends_slowly_gives_it_too_and_hours_do_not_wear_it() {
    let supply = Supply {
        mv: 9040.0,
        mohm: 104.0,
    };
    let mut meter = Meter::new();
    // Over two hours down from 2.16 A.
    for i in 0..55_000 {
        meter.read(
            &supply,
            95 + (2065.0 * (-f64::from(i) / 15_000.0).exp()) as u16,
        );
    }
    assert!((103..=105).contains(&meter.mohm().unwrap()));
    // A day at one level adds nothing and takes nothing away.
    for _ in 0..600_000 {
        meter.read(&supply, 95);
    }
    assert!((102..=106).contains(&meter.mohm().unwrap()));
}

#[test]
fn one_level_says_nothing() {
    let supply = Supply {
        mv: 5100.0,
        mohm: 100.0,
    };
    let mut meter = Meter::new();
    assert_eq!(meter.session.cable.fit(), None);
    for i in 0..500 {
        meter.read(&supply, 1500 + i % 299);
    }
    assert_eq!(meter.session.cable.fit(), None);
    meter.read(&supply, 1200);
    assert!(meter.session.cable.fit().is_some());
}

#[test]
fn another_voltage_starts_over_without_the_readings_across_it() {
    let mut meter = Meter::new();
    meter.plug(
        &Supply {
            mv: 5100.0,
            mohm: 100.0,
        },
        1500,
    );
    assert!(meter.mohm().is_some());
    // The change falls inside one average, with the current on its way too.
    let nine = Supply {
        mv: 9050.0,
        mohm: 100.0,
    };
    for (mv, ma) in [(6400, 1500), (8100, 900), (9000, 500)] {
        meter.take(mv, ma);
        assert_eq!(meter.session.cable.fit(), None);
    }
    for _ in 0..20 {
        meter.read(&nine, 500);
    }
    assert_eq!(meter.session.cable.load, [500; 2]);
    for _ in 0..20 {
        meter.read(&nine, 2000);
    }
    assert!((97..=103).contains(&meter.mohm().unwrap()));
    // Back to 5 V as the load leaves.
    meter.take(5100, 0);
    assert_eq!(meter.session.cable.fit(), None);
}

#[test]
fn a_bad_cable_is_no_change_of_voltage_however_sudden_the_load() {
    let supply = Supply {
        mv: 5200.0,
        mohm: 600.0,
    };
    let mut meter = Meter::new();
    for i in 0..60 {
        meter.read(&supply, if i / 10 % 2 == 0 { 0 } else { 2000 });
    }
    assert!((598..=602).contains(&meter.mohm().unwrap()));
}

#[test]
fn a_gap_starts_over() {
    let supply = Supply {
        mv: 5100.0,
        mohm: 100.0,
    };
    let mut meter = Meter::new();
    meter.plug(&supply, 2000);
    assert!(meter.mohm().is_some());
    meter.ms += 400;
    meter.read(&supply, 2000);
    assert_eq!(meter.session.cable.fit(), None);
}

#[test]
fn a_charger_that_moves_its_voltage_is_unclear() {
    // PPS: the phone asks for 20 mV more or less, as it likes.
    let mut meter = Meter::new();
    for i in 0..400u32 {
        let supply = Supply {
            mv: 8000.0 + f64::from((i % 40).abs_diff(20)) * 20.0,
            mohm: 100.0,
        };
        meter.read(&supply, 1000 + (i / 40 * 100) as u16);
    }
    assert!(meter.session.cable.fit().is_some());
    assert_eq!(meter.mohm(), None);
    // And one that raises it with the load has no resistance to show.
    let mut meter = Meter::new();
    meter.plug(
        &Supply {
            mv: 5000.0,
            mohm: -60.0,
        },
        2000,
    );
    assert_eq!(meter.session.cable.fit(), Some((0, 0)));
    assert_eq!(meter.mohm(), None);
}

#[test]
fn the_cable_record_round_trips_and_is_no_other_record() {
    for cable in [0, 1, 104, u16::MAX] {
        let cfg = Config {
            cable,
            ..Config::default()
        };
        let word = cfg.cable_record();
        assert_eq!(Config::read_cable(word), Some(cable));
        assert_eq!(Config::read(word), None);
        assert_eq!(Limits::read(word), None);
        assert_eq!(Config::read_auto(word), None);
        assert_eq!(Settings::decode(word), None);
        for other in [cfg.record(), cfg.limits.record(), cfg.auto_record()] {
            assert_eq!(Config::read_cable(other), None);
        }
        assert_eq!(Config::read_cable(word | 1 << 16), None);
        assert_eq!(Config::read_cable(u32::MAX), None);
    }
}

#[test]
fn holding_ok_saves_the_cable_to_compare_with() {
    let mut nav = Navigation::<false>::for_build(Page::Tabs(Tab::Stats), Settings::default());
    let mut hold = |cable: u16, keys: u8, ms: u32| {
        nav.cable = cable;
        let mut last = Input::default();
        for raw in [keys, 0] {
            for _ in 0..(ms / POLL_MS).max(DEFAULT_THRESHOLD.into()) {
                let (input, command) = nav.update(raw);
                assert!(command.is_none());
                last = input;
            }
        }
        last
    };
    hold(0, OK, 0);
    assert_eq!(hold(0, LEFT, 0).lab.panel, Panel::Cable);
    // Nothing measured, nothing saved; and a tap only leaves, as on other pages.
    let input = hold(0, OK, 1000);
    assert_eq!(
        (input.lab.panel, input.settings),
        (Panel::Cable, Settings::default())
    );
    let input = hold(104, OK, 0);
    assert_eq!(
        (input.page, input.settings),
        (Page::Tabs(Tab::Stats), Settings::default())
    );
    hold(104, OK, 0);
    hold(104, LEFT, 0);
    let input = hold(104, OK, 1000);
    assert_eq!(input.settings.lab.cable, 104);
    assert!(!input.editing());
    assert_eq!((input.lab.reset, input.dips_reset), (0, 0));
    // Another cable, not measured yet, keeps it.
    assert_eq!(hold(0, OK, 1000).settings.lab.cable, 104);
    let input = hold(96, OK, 1000);
    assert_eq!(input.settings.lab.cable, 96);
    let mut expected = Settings::default();
    expected.lab.cable = 96;
    assert_eq!(hold(96, BACK, 0).settings, expected);
}
