//! Volatile instruments, without control over the USB output. Only their
//! settings ([`Config`]) are kept in flash.
use crate::power_history::{GraphTrace, GraphWindow, History, Sample};
pub const SLOTS: usize = 16;
/// The rows of the settings page; the last two share one.
pub const NAMES: [&str; 6] = [
    "End below",
    "Low for",
    "Pause timer",
    "Power over",
    "Dim after",
    "Dim to",
];
// [`Config::record`] saves positions in these lists: only ever add at the end.
pub const LIMITS: [u16; 7] = [0, 10, 20, 30, 50, 100, 200];
pub const DELAYS: [u16; 5] = [15, 30, 60, 120, 300];
pub const POWER: [u16; 9] = [1, 2, 5, 10, 15, 20, 30, 45, 65];
pub const DIM: [u16; 6] = [0, 30, 60, 120, 300, 600];
pub const DIM_TO: [u16; 3] = [20, 10, 5];
/// Night mode's backlight in percent, and once idle.
const NIGHT_PERCENT: u16 = 10;
const NIGHT_IDLE_PERCENT: u16 = 5;
/// What STATS keeps across power cycles, in a flash record of its own beside the
/// settings word; builds without these pages ignore it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub end: u16,
    pub delay: u16,
    pub pause: bool,
    pub watts: u16,
    /// Seconds without a key until the backlight dims, 0 for never.
    pub dim: u16,
    /// The backlight to dim to, in percent.
    pub dim_to: u16,
    pub night: bool,
    /// Kept in a record of its own ([`Limits::record`]); [`Self::record`] leaves
    /// it out.
    pub limits: Limits,
    /// A CSV recording starts and stops by itself, with the load ([`AutoCsv`]).
    /// Kept in a record of its own too ([`Self::auto_record`]).
    pub auto_csv: bool,
    /// The cable to compare with, in mOhm ([`Droop::mohm`]), 0 for none. Kept in
    /// a record of its own too ([`Self::cable_record`]).
    pub cable: u16,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            end: 30,
            delay: 60,
            pause: false,
            watts: 5,
            dim: 120,
            dim_to: 20,
            night: false,
            limits: Limits([0; 3]),
            auto_csv: false,
            cable: 0,
        }
    }
}

/// The highest power, voltage and current without a warning, in the order and
/// units of [`GraphTrace`], 0 for no limit. A warning is all they do: nothing
/// here switches the output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits([u32; 3]);
/// Limits record: this tag in the top byte, then the position of each limit in
/// its list, 4 bits each in the order of the page. The bits in between stay zero.
const LIMITS_TAG: u32 = 0x4d;
const LIMIT_BITS: usize = 4;
impl Limits {
    /// The page's rows, in the order they are edited.
    pub const ROWS: [GraphTrace; 3] = [GraphTrace::Voltage, GraphTrace::Current, GraphTrace::Power];
    /// What a limit can be. Saved by position: only ever add at the end.
    pub const fn choices(trace: GraphTrace) -> &'static [u32] {
        match trace {
            GraphTrace::Voltage => &[0, 5300, 5500, 9500, 12_600, 15_800, 21_000, 29_000],
            GraphTrace::Current => &[0, 500, 1000, 1500, 2000, 2500, 3000, 3500, 4000, 5000, 6000],
            GraphTrace::Power => &[
                0, 5000, 10_000, 15_000, 20_000, 25_000, 30_000, 45_000, 60_000, 65_000, 100_000,
                140_000,
            ],
        }
    }
    pub fn get(self, trace: GraphTrace) -> Option<u32> {
        Some(self.0[trace as usize]).filter(|limit| *limit != 0)
    }
    pub fn any(self) -> bool {
        self != Self::default()
    }
    /// Change the limit at row `edit`, counted from 1.
    pub fn step(&mut self, edit: u8, right: bool) {
        if let Some(&trace) = Self::ROWS.get(usize::from(edit).wrapping_sub(1)) {
            let limit = &mut self.0[trace as usize];
            *limit = cycle(Self::choices(trace), *limit, right);
        }
    }
    /// The flash record keeping these limits.
    pub fn record(self) -> u32 {
        let mut word = LIMITS_TAG << 24;
        for (row, trace) in Self::ROWS.into_iter().enumerate() {
            let limit = self.0[trace as usize];
            let at = Self::choices(trace).iter().position(|v| *v == limit);
            word |= (at.unwrap_or_default() as u32) << (row * LIMIT_BITS);
        }
        word
    }
    /// Unpack [`Self::record`]: `None` unless `word` is one.
    pub fn read(word: u32) -> Option<Self> {
        if word >> (Self::ROWS.len() * LIMIT_BITS)
            != LIMITS_TAG << (24 - Self::ROWS.len() * LIMIT_BITS)
        {
            return None;
        }
        let mut limits = Self::default();
        for (row, trace) in Self::ROWS.into_iter().enumerate() {
            let at = word >> (row * LIMIT_BITS) & ((1 << LIMIT_BITS) - 1);
            limits.0[trace as usize] = *Self::choices(trace).get(at as usize)?;
        }
        Some(limits)
    }
}
/// Compared cable record: this tag in the top byte and the mOhm in the lowest 16
/// bits. The byte in between stays zero.
const CABLE_TAG: u32 = 0x6f;
/// Automatic CSV record: this tag in the top byte and 1 in the lowest bit for on.
const AUTO_TAG: u32 = 0x61;
/// The least current to go on with an interrupted recording.
const RESUME_MA: u16 = 10;
/// Starts a CSV recording when a load arrives, and stops it after the charge
/// seems complete. One started or stopped by hand is left alone. One that lost its
/// power goes on with the first current, whether this is on or not.
#[derive(Default)]
pub struct AutoCsv {
    /// The load that is there was already seen: one recording for each.
    load: bool,
    /// The recording was started here.
    running: bool,
    /// When the current fell below [`Config::end`], and the last reading.
    low: Option<u64>,
    last: u64,
}
impl AutoCsv {
    /// Take a steady reading at `ms`, with [`Session::armed`], whether a recording
    /// runs and whether one waits to go on. True to start one or go on with it, or
    /// to stop the one that runs.
    pub fn step(
        &mut self,
        ms: u64,
        ma: Option<u16>,
        armed: bool,
        recording: bool,
        waiting: bool,
        cfg: Config,
    ) -> bool {
        let load = cfg.auto_csv && armed;
        let arrives = load && !self.load;
        self.load = load;
        self.running &= recording && cfg.auto_csv;
        // Timed here and not by the session, which can be cleared meanwhile. As
        // there, an outage says nothing about the charge.
        if ma.is_none_or(|ma| ma >= cfg.end) || ms.saturating_sub(self.last) > 500 {
            self.low = None;
        }
        self.last = ms;
        let ended = ma.is_some_and(|ma| ma < cfg.end)
            && ms - *self.low.get_or_insert(ms) >= u64::from(cfg.delay) * 1000;
        // Without a load, as at a PC to export it, it keeps waiting.
        let resumes = waiting && ma.is_some_and(|ma| ma >= cfg.end.max(RESUME_MA));
        let toggles = self.running && ended || (arrives || resumes) && !recording;
        if toggles {
            self.running = !recording;
        }
        toggles
    }
}
/// Settings record: this tag in the top byte, then the fields from the shifts
/// below up. The bits in between stay zero.
const RECORD_TAG: u32 = 0x4c;
const DELAY_SHIFT: u32 = 3;
const WATTS_SHIFT: u32 = 6;
const DIM_SHIFT: u32 = 10;
const DIM_TO_SHIFT: u32 = 13;
const PAUSE_SHIFT: u32 = 16;
const NIGHT_SHIFT: u32 = 17;
const UNUSED_SHIFT: u32 = 18;
impl Config {
    /// The flash record keeping these settings.
    pub fn record(self) -> u32 {
        let at =
            |list: &[u16], value| list.iter().position(|v| *v == value).unwrap_or_default() as u32;
        RECORD_TAG << 24
            | at(&LIMITS, self.end)
            | at(&DELAYS, self.delay) << DELAY_SHIFT
            | at(&POWER, self.watts) << WATTS_SHIFT
            | at(&DIM, self.dim) << DIM_SHIFT
            | at(&DIM_TO, self.dim_to) << DIM_TO_SHIFT
            | u32::from(self.pause) << PAUSE_SHIFT
            | u32::from(self.night) << NIGHT_SHIFT
    }
    /// Unpack [`Self::record`]: `None` unless `word` is one.
    pub fn read(word: u32) -> Option<Self> {
        if word >> UNUSED_SHIFT != RECORD_TAG << (24 - UNUSED_SHIFT) {
            return None;
        }
        // Each field ends where the next one starts.
        let at = |list: &[u16], from: u32, to: u32| {
            list.get((word >> from & ((1 << (to - from)) - 1)) as usize)
                .copied()
        };
        Some(Self {
            end: at(&LIMITS, 0, DELAY_SHIFT)?,
            delay: at(&DELAYS, DELAY_SHIFT, WATTS_SHIFT)?,
            watts: at(&POWER, WATTS_SHIFT, DIM_SHIFT)?,
            dim: at(&DIM, DIM_SHIFT, DIM_TO_SHIFT)?,
            dim_to: at(&DIM_TO, DIM_TO_SHIFT, PAUSE_SHIFT)?,
            pause: word >> PAUSE_SHIFT & 1 != 0,
            night: word >> NIGHT_SHIFT & 1 != 0,
            limits: Limits::default(),
            auto_csv: false,
            cable: 0,
        })
    }
    /// The flash record keeping [`Self::cable`].
    pub fn cable_record(self) -> u32 {
        CABLE_TAG << 24 | u32::from(self.cable)
    }
    /// Unpack [`Self::cable_record`]: `None` unless `word` is one.
    pub fn read_cable(word: u32) -> Option<u16> {
        (word >> 16 == CABLE_TAG << 8).then_some(word as u16)
    }
    /// The flash record keeping [`Self::auto_csv`].
    pub fn auto_record(self) -> u32 {
        AUTO_TAG << 24 | u32::from(self.auto_csv)
    }
    /// Unpack [`Self::auto_record`]: `None` unless `word` is one.
    pub fn read_auto(word: u32) -> Option<bool> {
        (word >> 1 == AUTO_TAG << 23).then_some(word & 1 != 0)
    }
    /// Change the setting at row `edit`, counted from 1.
    pub fn step(&mut self, edit: u8, right: bool) {
        match edit {
            1 => self.end = cycle(&LIMITS, self.end, right),
            2 => self.delay = cycle(&DELAYS, self.delay, right),
            3 => self.pause = !self.pause,
            4 => self.watts = cycle(&POWER, self.watts, right),
            5 => self.dim = cycle(&DIM, self.dim, right),
            6 => self.dim_to = cycle(&DIM_TO, self.dim_to, right),
            _ => {}
        }
    }
    /// What OK edits after row `edit`, 0 for none: the level to dim to only
    /// matters while dimming is on.
    pub fn after(self, edit: u8) -> u8 {
        if edit >= 6 || edit == 5 && self.dim == 0 {
            0
        } else {
            edit + 1
        }
    }
    /// The backlight in percent, `inactive` seconds after the last key, for a
    /// screen set to `percent`. Neither night mode nor dimming brightens it.
    pub fn backlight(self, percent: u8, inactive: u64) -> u8 {
        let idle = self.dim != 0 && inactive >= u64::from(self.dim);
        let limit = match (self.night, idle) {
            (true, true) => NIGHT_IDLE_PERCENT,
            (true, false) => NIGHT_PERCENT,
            (false, true) => self.dim_to,
            (false, false) => return percent,
        };
        percent.min(limit as u8)
    }
}
pub fn cycle<T: Eq + Copy>(items: &[T], value: T, right: bool) -> T {
    let i = items.iter().position(|v| *v == value).unwrap_or_default();
    items[(i + if right { 1 } else { items.len() - 1 }) % items.len()]
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    Dips,
    Session,
    Energy,
    Events,
    Settings,
    Limits,
    Extremes,
    Stability,
    Night,
    Cable,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    pub panel: Panel,
    pub quantity: GraphTrace,
    pub edit: u8,
    /// Number of the selected event; 0 follows the newest.
    pub event: u32,
    pub reset: u8,
}
/// What EVENTS can pick and open. The meter task publishes it for the buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target {
    /// The newest event's number, and how many events are kept.
    pub newest: u32,
    pub count: u8,
    /// The selection that `trace` and `point` belong to.
    pub event: u32,
    pub trace: GraphTrace,
    /// The AUTO point containing the event, while the history still has it.
    pub point: Option<u16>,
}
impl Target {
    pub const NONE: Self = Self {
        newest: 0,
        count: 0,
        event: 0,
        trace: GraphTrace::Power,
        point: None,
    };
}
impl Controls {
    pub fn step(&mut self, right: bool, events: Target) {
        if self.edit == 0 {
            use Panel::*;
            self.panel = cycle(
                &[
                    Dips, Session, Energy, Events, Settings, Limits, Extremes, Stability, Night,
                    Cable,
                ],
                self.panel,
                right,
            );
            self.event = 0;
        } else if self.panel == Panel::Events {
            let oldest = events.newest - u32::from(events.count.saturating_sub(1));
            let from = if self.event == 0 {
                events.newest
            } else {
                self.event
            };
            self.event = if right {
                from.saturating_add(1)
            } else {
                from.saturating_sub(1)
            }
            .clamp(oldest, events.newest);
        }
    }
    /// [`Config`] is being edited, by [`Config::step`] or [`Limits::step`].
    pub fn configuring(&self) -> bool {
        matches!(self.panel, Panel::Settings | Panel::Limits) && self.edit != 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Dip,
    Peak,
    Voltage,
    Done,
    Resume,
    Interruption,
    /// Over its limit, which "before" stores. Watts are in hundredths here.
    Over(GraphTrace),
}
impl Kind {
    pub fn trace(self) -> GraphTrace {
        match self {
            Self::Over(trace) => trace,
            Self::Dip | Self::Voltage => GraphTrace::Voltage,
            _ => GraphTrace::Current,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub ms: u64,
    pub kind: Kind,
    pub value: u16,
    pub before: u16,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Extreme {
    pub ms: u64,
    pub value: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct VoltageStats {
    pub n: u32,
    sum: u64,
    squares: u64,
}

impl VoltageStats {
    fn push(&mut self, mv: u16) {
        // Even u32::MAX readings of u16::MAX mV fit both accumulators.
        if self.n != u32::MAX {
            let v = u64::from(mv);
            self.n += 1;
            self.sum += v;
            self.squares += v * v;
        }
    }

    /// Mean mV, population sigma in hundredths of mV, CV in 0.001%.
    /// Centre before converting to float to retain sub-mV variance.
    pub fn report(&self) -> Option<(u32, u32, Option<u32>)> {
        let n = u64::from(self.n);
        let centre = self.sum.checked_div(n)?;
        let remainder = self.sum % n;
        let residual = self.squares - centre * self.sum - centre * remainder;
        let fraction = remainder as f32 / n as f32;
        let variance = residual as f32 / n as f32 - fraction * fraction;
        let sigma = libm::sqrtf(variance.max(0.0));
        let cv = (self.sum != 0)
            .then_some((100_000.0 * sigma / (centre as f32 + fraction) + 0.5) as u32);
        Some((
            ((self.sum + n / 2) / n) as u32,
            (sigma * 100.0 + 0.5) as u32,
            cv,
        ))
    }
}

/// A step in voltage that the load does not explain is another voltage from the
/// charger, and what was measured before it says nothing of what follows.
const VOLTAGE_STEP_MV: u32 = 100;
/// The most resistance taken for a cable: more is a change of voltage.
const MOST_OHM: u32 = 2;
/// Readings left out after such a step, which their averages may still hold.
const SETTLING: u8 = 3;

/// How much the voltage falls with the load: the resistance of all that is before
/// the meter, which is the charger and its cable. A line fitted to the steady
/// readings since the charger last changed its voltage.
#[derive(Clone, Copy, Debug, Default)]
pub struct Droop {
    /// Readings still to leave out.
    settling: u8,
    n: i64,
    /// Of mA, mV and their products. Years of readings fit.
    amps: i64,
    volts: i64,
    amps_amps: i64,
    amps_volts: i64,
    volts_volts: i64,
    /// Lowest and highest mA.
    pub load: [u16; 2],
}
impl Droop {
    /// The load must change this much, in mA, for the fall to stand out.
    pub const LEAST_LOAD: u16 = 300;
    /// And the line must explain this much of it, in tenths of a percent.
    pub const LEAST_FIT: u32 = 900;

    /// Add a steady reading; `before` is the last one unless there was a gap.
    fn push(&mut self, now: Sample, before: Option<Sample>) {
        let same = before.is_some_and(|before| {
            let step = u32::from(now.mv.abs_diff(before.mv));
            let load = u32::from(now.ma.abs_diff(before.ma));
            step <= VOLTAGE_STEP_MV
                || (now.mv < before.mv) == (now.ma > before.ma) && step <= load * MOST_OHM
        });
        if !same {
            *self = Self {
                settling: SETTLING,
                ..Self::default()
            };
        }
        if self.settling != 0 {
            self.settling -= 1;
            return;
        }
        if self.n == 0 {
            self.load = [now.ma; 2];
        }
        self.load = [self.load[0].min(now.ma), self.load[1].max(now.ma)];
        let (ma, mv) = (i64::from(now.ma), i64::from(now.mv));
        self.n += 1;
        self.amps += ma;
        self.volts += mv;
        self.amps_amps += ma * ma;
        self.amps_volts += ma * mv;
        self.volts_volts += mv * mv;
    }

    /// The fitted mOhm, and how much of the changes in voltage they explain in
    /// tenths of a percent. `None` until the load has changed enough.
    pub fn fit(&self) -> Option<(u16, u32)> {
        if self.load[1] - self.load[0] < Self::LEAST_LOAD {
            return None;
        }
        // The products of the distances to the averages, exact until the last
        // division: the averages are far larger than what is looked for.
        let spread = |products: i64, a: i64, b: i64| {
            let (mean, rest) = (a / self.n, a % self.n);
            products - mean * b - b / self.n * rest - rest * (b % self.n) / self.n
        };
        let amps = spread(self.amps_amps, self.amps, self.amps);
        let volts = spread(self.volts_volts, self.volts, self.volts);
        let falls = -spread(self.amps_volts, self.amps, self.volts);
        if amps <= 0 || volts <= 0 || falls <= 0 {
            return Some((0, 0));
        }
        let mohm = (falls * 1000 + amps / 2) / amps;
        let falls = falls as f32;
        let fit = falls / amps as f32 * (falls / volts as f32);
        Some((
            u16::try_from(mohm).unwrap_or(u16::MAX),
            ((fit * 1000.0 + 0.5) as u32).min(1000),
        ))
    }

    /// The resistance before the meter, once the readings agree on it.
    pub fn mohm(&self) -> Option<u16> {
        self.fit()
            .and_then(|(mohm, fit)| (fit >= Self::LEAST_FIT).then_some(mohm))
    }
}

// Report a possible interruption only after recovery. Missing samples,
// slow taper and prolonged standby must not be interpreted as disconnects.
#[derive(Clone, Copy, Debug, Default)]
struct Interruption {
    loaded_ms: u16,
    low: Option<(u64, u16)>,
}
impl Interruption {
    fn update(&mut self, ms: u64, dt: u16, previous: u16, ma: u16) -> Option<(u64, u16, u16)> {
        if let Some((start, value)) = self.low {
            let duration = ms - start;
            if duration > 10_000 || ma >= 100 {
                self.low = None;
                if (200..=10_000).contains(&duration) && ma >= 100 {
                    return Some((start, value, duration as u16));
                }
            }
        }
        if ma >= 100 && previous >= 100 {
            self.loaded_ms = self.loaded_ms.saturating_add(dt);
        } else {
            if self.loaded_ms >= 1000 && ma <= 30 {
                self.low = Some((ms, ma));
            }
            self.loaded_ms = 0;
        }
        None
    }
}

/// A warning ends once no reading was over the limit for this long: hovering
/// around the limit stays one warning.
const CALM: u64 = 2000;
/// How long the warning stays on screen after the last reading over the limit,
/// and on the pages it only visits, after the first one.
const SHOWN: u64 = 5000;

/// The notice that measuring stopped takes this much of every
/// [`LOST_EVERY`] on the pages that need their bottom line.
const LOST_SHOWN: u64 = 3000;
const LOST_EVERY: u64 = 10_000;

/// Whether to show now that measuring stopped at `since`. It lasts until the
/// meter loses power, so only a page that can spare its bottom line passes
/// `stay`: the others keep their key hints and the fault's details readable.
pub const fn lost_notice(now: u64, since: u64, stay: bool) -> bool {
    stay || now.saturating_sub(since) % LOST_EVERY < LOST_SHOWN
}

/// One limit's warning.
#[derive(Clone, Copy, Debug, Default)]
struct Watch {
    on: bool,
    /// The first and last reading over the limit, and the highest.
    since: u64,
    last: u64,
    peak: u32,
}

/// What the warning on screen says, in the units of [`GraphTrace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warning {
    pub trace: GraphTrace,
    pub limit: u32,
    pub peak: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Session {
    log: [Event; SLOTS],
    extremes: [[Extreme; 2]; 3],
    /// `extremes` holds a reading.
    seen: bool,
    pub voltage: VoltageStats,
    pub cable: Droop,
    interruption: Interruption,
    pub count: u8,
    /// Events ever recorded, which is also the newest one's number.
    added: u32,
    last: Option<(u64, Sample)>,
    pub started: u64,
    pub measured: u64,
    pub active: u64,
    pub above: u64,
    pub compared: u64,
    pub total: u64,
    pub interval: [u64; 4],
    pub interval_no: u32,
    cfg: Config,
    high: u64,
    pub low: u64,
    pub armed: bool,
    pub done: bool,
    pub since: u64,
    base: u16,
    candidate: u16,
    stable: u64,
    peak: u16,
    peak_at: u64,
    dipping: bool,
    watches: [Watch; 3],
    /// Warnings so far.
    pub warnings: u16,
    pub frames: u16,
    pub fps: u16,
    frame_ms: u64,
}
impl Session {
    pub fn extremes(&self, trace: GraphTrace) -> Option<[Extreme; 2]> {
        self.seen.then(|| self.extremes[trace as usize])
    }
    /// A reading between two calls of [`Self::sample`]: a short peak or dip counts
    /// here, before those average it away. Everything timed or compared with a
    /// threshold keeps to the steadier readings of `sample`.
    pub fn quick(&mut self, ms: u64, sample: Option<Sample>, dip: bool) {
        let Some(sample) = sample else { return };
        self.observe(ms, sample);
        let before = self.last.map_or(sample.mv, |(_, steady)| steady.mv);
        self.track_dip(ms, sample.mv, before, dip);
    }
    /// One record per dip, moved to its lowest reading so far.
    fn track_dip(&mut self, ms: u64, mv: u16, before: u16, dip: bool) {
        if dip && !self.dipping {
            self.add(ms, Kind::Dip, mv, before);
        } else if dip
            && let Some(event) = self.log.iter_mut().find(|e| e.kind == Kind::Dip)
            && mv < event.value
        {
            event.value = mv;
            event.ms = ms;
        }
        self.dipping = dip;
    }
    fn observe(&mut self, ms: u64, sample: Sample) {
        for trace in GraphTrace::ALL {
            let [min, max] = &mut self.extremes[trace as usize];
            let value = trace.value(sample);
            if !self.seen || value < min.value {
                *min = Extreme { ms, value };
            }
            if !self.seen || value > max.value {
                *max = Extreme { ms, value };
            }
        }
        self.seen = true;
    }
    /// Compare a steady reading with the limits: a peak shorter than its average
    /// shows in the extremes only. One record per warning, moved to its highest
    /// reading so far.
    fn check_limits(&mut self, ms: u64, sample: Sample) {
        for trace in GraphTrace::ALL {
            let Some(limit) = self.cfg.limits.get(trace) else {
                continue;
            };
            let value = trace.value(sample);
            let watch = &mut self.watches[trace as usize];
            if value <= limit {
                watch.on &= ms.saturating_sub(watch.last) < CALM;
                continue;
            }
            watch.last = ms;
            let stored = |value: u32| {
                let scale = if trace == GraphTrace::Power { 10 } else { 1 };
                u16::try_from(value / scale).unwrap_or(u16::MAX)
            };
            if !watch.on {
                *watch = Watch {
                    on: true,
                    since: ms,
                    last: ms,
                    peak: value,
                };
                self.warnings = self.warnings.saturating_add(1);
                self.add(ms, Kind::Over(trace), stored(value), stored(limit));
            } else if value > watch.peak {
                watch.peak = value;
                if let Some(event) = self.log.iter_mut().find(|e| e.kind == Kind::Over(trace)) {
                    event.value = stored(value);
                    event.ms = ms;
                }
            }
        }
    }
    /// A reading is over its limit, or was less than [`CALM`] ago.
    pub fn over(&self) -> bool {
        self.watches.iter().any(|watch| watch.on)
    }
    /// The newest warning to show. A page that needs its bottom line passes
    /// `stay` false, and gets it back soon even while the reading stays over.
    pub fn warning(&self, now: u64, stay: bool) -> Option<Warning> {
        GraphTrace::ALL
            .into_iter()
            .map(|trace| (trace, self.watches[trace as usize]))
            .filter(|(_, watch)| {
                let from = if stay { watch.last } else { watch.since };
                watch.since != 0 && now.saturating_sub(from) < SHOWN
            })
            .max_by_key(|(_, watch)| watch.since)
            .and_then(|(trace, watch)| {
                Some(Warning {
                    trace,
                    limit: self.cfg.limits.get(trace)?,
                    peak: watch.peak,
                })
            })
    }
    /// `cfg` with the limits in use: while they are edited, the values passed on
    /// the way must not warn.
    pub fn in_use(&self, mut cfg: Config, editing: bool) -> Config {
        if editing {
            cfg.limits = self.cfg.limits;
        }
        cfg
    }
    pub fn event(&self, offset: u8) -> Option<Event> {
        (offset < self.count).then(|| self.log[offset as usize])
    }
    /// Offset of event `number` from the newest, so later events cannot
    /// replace the one on screen. 0 is the newest; a dropped event gives the
    /// oldest one kept.
    pub fn position(&self, number: u32) -> Option<u8> {
        let oldest = self.count.checked_sub(1)?;
        Some(match number {
            0 => 0,
            _ => (self.added.saturating_sub(number)).min(oldest.into()) as u8,
        })
    }
    fn add(&mut self, ms: u64, kind: Kind, value: u16, before: u16) {
        self.log.rotate_right(1);
        self.log[0] = Event {
            ms,
            kind,
            value,
            before,
        };
        self.count = (self.count + 1).min(SLOTS as u8);
        self.added += 1;
    }
    pub fn avg_mw(&self) -> u32 {
        self.total.checked_div(self.measured).unwrap_or(0) as u32
    }
    pub fn frame(&mut self, ms: u64) {
        self.frames = self.frames.saturating_add(1);
        let dt = ms.saturating_sub(self.frame_ms);
        if dt >= 1000 {
            self.fps = ((u64::from(self.frames) * 1000 + dt / 2) / dt) as u16;
            self.frames = 0;
            self.frame_ms = ms;
        }
    }
    fn reset_end(&mut self) {
        self.high = 0;
        self.low = 0;
        self.armed = false;
        self.done = false;
    }
    pub fn sample(&mut self, ms: u64, s: Option<Sample>, cfg: Config, dip: bool) {
        if self.cfg.end != cfg.end || self.cfg.delay != cfg.delay {
            self.reset_end();
        }
        if self.cfg.watts != cfg.watts {
            self.above = 0;
            self.compared = 0;
        }
        for trace in GraphTrace::ALL {
            if self.cfg.limits.get(trace) != cfg.limits.get(trace) {
                self.watches[trace as usize] = Watch::default();
            }
        }
        self.cfg = cfg;
        let old = self.last;
        self.last = s.map(|r| (ms, r));
        let Some(r) = s else {
            self.interruption = Interruption::default();
            self.low = 0;
            self.high = 0;
            self.stable = 0;
            return;
        };
        self.observe(ms, r);
        self.check_limits(ms, r);
        self.voltage.push(r.mv);
        let before = old.filter(|(t, _)| ms.saturating_sub(*t) <= 500);
        self.cable.push(r, before.map(|(_, before)| before));
        if self.started == 0 {
            self.started = ms.max(1);
        }
        let start = ms.saturating_sub(self.started);
        let interval = (start / 60000) as u32;
        if interval != self.interval_no {
            for _ in 0..interval.saturating_sub(self.interval_no).min(4) {
                self.interval.rotate_right(1);
                self.interval[0] = 0;
            }
            self.interval_no = interval;
        }
        // Do not integrate across gaps or infer charge completion during them.
        let Some((dt, p)) = old.and_then(|(t, p)| {
            ms.checked_sub(t)
                .filter(|dt| *dt > 0 && *dt <= 500)
                .map(|d| (d, p))
        }) else {
            self.interruption = Interruption::default();
            self.low = 0;
            self.high = 0;
            self.stable = 0;
            self.candidate = r.mv;
            return;
        };
        let mw = (u64::from(r.mw) + u64::from(p.mw)) / 2;
        self.total += mw * dt;
        self.measured += dt;
        self.compared += dt;
        if mw > u64::from(cfg.watts) * 1000 {
            self.above += dt;
        }
        let current = dt.min(start % 60000);
        self.interval[0] += mw * current;
        self.interval[1] += mw * (dt - current);
        let cutoff = cfg.end.max(1);
        if r.ma >= cutoff && p.ma >= cutoff {
            self.active += dt;
        }
        self.track_dip(ms, r.mv, p.mv, dip);
        // A step must persist for 300 ms. Transient dips are recorded separately.
        if r.mv.abs_diff(self.candidate) > 250 {
            self.candidate = r.mv;
            self.stable = 0;
        } else {
            self.stable += dt;
        }
        if self.stable >= 300 && (self.base == 0 || self.base.abs_diff(r.mv) >= 750) {
            if self.base != 0 {
                self.add(ms, Kind::Voltage, r.mv, self.base);
            }
            self.base = r.mv;
        }
        // Coalesce the rising part of a surge into one record.
        if r.ma >= p.ma.saturating_add(100)
            && r.ma > 100
            && (self.peak_at == 0 || ms.saturating_sub(self.peak_at) > 1500)
        {
            self.peak_at = ms;
            self.peak = r.ma;
            self.add(ms, Kind::Peak, r.ma, p.ma);
        } else if self.peak_at != 0 && ms.saturating_sub(self.peak_at) <= 1500 && r.ma > self.peak {
            self.peak = r.ma;
            if let Some(event) = self.log.iter_mut().find(|e| e.kind == Kind::Peak) {
                event.value = r.ma;
                event.ms = ms;
            }
        }
        if let Some((start, current, duration)) =
            self.interruption.update(ms, dt as u16, p.ma, r.ma)
        {
            // The interval is only known at recovery. Its timestamp points
            // to the first low reading, and "before" stores the duration.
            self.add(start, Kind::Interruption, current, duration);
        }
        if cfg.end == 0 {
            return;
        }
        let high = cfg.end + 10.max(cfg.end / 4);
        if r.ma >= high && p.ma >= high {
            self.high += dt;
            if self.high >= 5000 {
                if self.done {
                    self.add(ms, Kind::Resume, r.ma, 0);
                }
                self.armed = true;
                self.done = false;
            }
        } else {
            self.high = 0;
        }
        if self.armed && !self.done && r.ma < cfg.end && p.ma < cfg.end {
            self.low += dt;
            if self.low >= u64::from(cfg.delay) * 1000 {
                self.done = true;
                self.since = ms;
                self.armed = false;
                self.add(ms, Kind::Done, r.ma, cfg.end);
            }
        } else {
            self.low = 0;
        }
    }
    /// The selected event's trace and containing AUTO bucket. An event outside
    /// the history has no point, never a fake one.
    pub fn target(&self, number: u32, h: &History) -> Target {
        let mut target = Target {
            newest: self.added,
            count: self.count,
            event: number,
            ..Target::NONE
        };
        let Some(e) = self.position(number).and_then(|at| self.event(at)) else {
            return target;
        };
        target.trace = e.kind.trace();
        let now = h.newest_ms(GraphWindow::Auto);
        let span = h.auto_span();
        let age = now.saturating_sub(e.ms);
        if age > u64::from(span.width_ms) || e.ms < h.first_timestamp() {
            return target;
        }
        let phase = h.block_phase();
        let lo = span.lower_bound(age as u32, phase);
        // A timestamp labels the START of a bucket, so the first bucket at
        // least this old contains the event. Never round into the next bin,
        // or move an expired event to the oldest remaining neighbour.
        if h.reader(GraphWindow::Auto)(lo).is_some() {
            target.point = Some(lo as u16);
        }
        target
    }
}

/// Night mode only changes the final frame and the backlight. Preserve red and green distinctions while attenuating blue.
pub fn warm(rgb: u16) -> u16 {
    (rgb & 0xf800) | ((((rgb >> 5) & 63) * 3 / 4) << 5) | ((rgb & 31) / 3)
}
