//! Session and event pages. All display strings fit the 240 px panel.
use super::*;
use firmware_core::lab::{Controls, Droop, Kind, Limits, NAMES, Panel, Session, Warning};
use firmware_core::power_history::{Cursors, Frozen, GraphTrace};
use firmware_core::settings::Settings;
fn seconds(ms: u64) -> Label {
    Label::starting(b"").fixed_u64(ms / 1000, 0).push(b"s")
}
fn option(v: bool) -> Label {
    Label::starting(if v { b"YES" } else { b"NO" })
}
fn units(n: u16, unit: &[u8]) -> Label {
    if n == 0 {
        Label::starting(b"OFF")
    } else {
        Label::number(n.into(), 0).push(unit)
    }
}
/// A limit as short as it can be: "5.5V", "3A" or "65W".
fn limit(trace: GraphTrace, value: u32) -> Label {
    if value.is_multiple_of(1000) {
        Label::number(value / 1000, 0)
    } else {
        Label::number(value / 100, 1)
    }
    .push(trace.unit().as_bytes())
}
pub fn draw<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    s: &Session,
    c: Controls,
    settings: &Settings,
    available: bool,
) {
    draw_header(target, header);
    let cfg = settings.lab;
    let unit = |v: u64| Label::starting(b"").fixed_u64(v / 3600, 3).push(b"mWh");
    let help;
    let rows = match c.panel {
        Panel::Dips => return,
        Panel::Cable => return cable(target, header, &s.cable, cfg.cable),
        Panel::Session => {
            help = "< > pages  hold OK clear";
            let state = if cfg.end == 0 {
                Label::starting(b"OFF")
            } else if s.done {
                Label::starting(b"DONE?")
            } else if s.low != 0 {
                seconds(s.low)
                    .push(b"/")
                    .fixed(cfg.delay.into(), 0)
                    .push(b"s")
            } else if s.armed {
                Label::starting(b"ARMED")
            } else {
                Label::starting(b"WAIT")
            };
            let fraction = match (s.above * 1000).checked_div(s.compared) {
                Some(v) => Label::number(v as u32, 1).push(b"%"),
                None => Label::starting(b"--"),
            };
            [
                ("SESSION", state),
                ("Average", Label::number(s.avg_mw(), 3).push(b"W")),
                ("Active", seconds(s.active)),
                ("Idle", seconds(s.measured - s.active)),
                (
                    "Above",
                    units(cfg.watts, b"W ").push(fraction.as_str().as_bytes()),
                ),
            ]
        }
        Panel::Energy => {
            help = "< > pages  hold OK clear";
            let bucket = |i: usize| {
                if i as u32 > s.interval_no {
                    Label::starting(b"--")
                } else {
                    unit(s.interval[i])
                }
            };
            [
                ("ENERGY", unit(s.total)),
                ("This min", bucket(0)),
                ("Prev min", bucket(1)),
                ("2 min ago", bucket(2)),
                ("3 min ago", bucket(3)),
            ]
        }
        Panel::Events => {
            help = if c.edit == 0 {
                "< > pages  OK select"
            } else if available {
                "< > pick  OK graph"
            } else {
                "< > pick  BACK exit"
            };
            let at = s.position(c.event).unwrap_or_default();
            let Some(e) = s.event(at) else {
                text(
                    target,
                    &BOLD,
                    "NO EVENTS",
                    Point::new(LEFT, 60),
                    HorizontalAlignment::Left,
                    YELLOW,
                );
                hint(target, header, "< > pages  BACK exit");
                return;
            };
            let name = match e.kind {
                Kind::Dip => b"DIP" as &[u8],
                Kind::Peak => b"PEAK",
                Kind::Voltage => b"V CHANGE",
                Kind::Done => b"DONE?",
                Kind::Resume => b"RESUME",
                Kind::Interruption => b"PAUSE?",
                Kind::Over(GraphTrace::Voltage) => b"OVER V",
                Kind::Over(GraphTrace::Current) => b"OVER A",
                Kind::Over(GraphTrace::Power) => b"OVER W",
            };
            let decimals = if e.kind == Kind::Over(GraphTrace::Power) {
                2
            } else {
                3
            };
            // DONE? and RESUME have no earlier reading to compare with.
            let reading = match e.kind {
                Kind::Done | Kind::Resume => Label::new(),
                _ => Label::number(e.before.into(), decimals).push(b" > "),
            }
            .fixed(e.value.into(), decimals)
            .push(e.kind.trace().unit().as_bytes());
            [
                (
                    "EVENTS",
                    Label::number(u32::from(at) + 1, 0)
                        .push(b"/")
                        .fixed(s.count.into(), 0),
                ),
                ("Type", Label::starting(name)),
                ("Uptime", Label::starting(b"").fixed_u64(e.ms, 3).push(b"s")),
                if e.kind == Kind::Interruption {
                    ("Duration", Label::number(u32::from(e.before), 3).push(b"s"))
                } else {
                    ("Reading", reading)
                },
                (
                    "Graph",
                    Label::starting(if available { b"AUTO" } else { b"EXPIRED" }),
                ),
            ]
        }
        Panel::Extremes => {
            help = "< > pages  OK W/V/A";
            let pair = s.extremes(c.quantity);
            let reading = |i: usize| {
                pair.map_or_else(missing, |p| {
                    Label::number(p[i].value, 3).push(c.quantity.unit().as_bytes())
                })
            };
            let when = |i: usize| {
                pair.map_or_else(missing, |p| Label::new().fixed_u64(p[i].ms, 3).push(b"s"))
            };
            [
                ("MIN/MAX", Label::starting(c.quantity.label().as_bytes())),
                ("Min", reading(0)),
                ("Uptime", when(0)),
                ("Max", reading(1)),
                ("Uptime", when(1)),
            ]
        }
        Panel::Stability => {
            help = "< > pages  BACK exit";
            let report = s.voltage.report();
            let span = s
                .extremes(GraphTrace::Voltage)
                .map(|[min, max]| max.value - min.value);
            [
                ("STABILITY", Label::starting(b"BUS V")),
                (
                    "Mean",
                    report.map_or_else(missing, |(v, _, _)| Label::number(v, 3).push(b"V")),
                ),
                (
                    "Std dev",
                    report.map_or_else(missing, |(_, sd, _)| Label::number(sd, 2).push(b"mV")),
                ),
                (
                    "CV",
                    report
                        .and_then(|(_, _, cv)| cv)
                        .map_or_else(missing, |cv| Label::number(cv, 3).push(b"%")),
                ),
                (
                    "Max-min",
                    span.map_or_else(missing, |v| Label::number(v, 0).push(b"mV")),
                ),
            ]
        }
        Panel::Night => {
            help = "< > pages  OK toggle";
            let level =
                |inactive| Label::number(settings.backlight_percent(inactive).into(), 0).push(b"%");
            [
                (
                    "NIGHT",
                    Label::starting(if cfg.night { b"ON" } else { b"OFF" }),
                ),
                (
                    "Palette",
                    Label::starting(if cfg.night { b"Warm" } else { b"Normal" }),
                ),
                (
                    "Brightness",
                    if cfg.night {
                        level(0)
                    } else {
                        Label::starting(b"Settings")
                    },
                ),
                ("Dim after", units(cfg.dim, b"s")),
                (
                    "Dim level",
                    if cfg.dim == 0 {
                        missing()
                    } else {
                        level(u64::MAX)
                    },
                ),
            ]
        }
        Panel::Settings => {
            help = if c.edit == 0 {
                "< > pages  OK edit"
            } else {
                "< > set  OK next  BACK"
            };
            [
                (NAMES[0], units(cfg.end, b"mA")),
                (NAMES[1], units(cfg.delay, b"s")),
                (NAMES[2], option(cfg.pause)),
                (NAMES[3], units(cfg.watts, b"W")),
                // Two settings share the row, each alone while edited.
                match c.edit {
                    6 => (NAMES[5], units(cfg.dim_to, b"%")),
                    5 => (NAMES[4], units(cfg.dim, b"s")),
                    _ if cfg.dim == 0 => (NAMES[4], units(0, b"")),
                    _ => (
                        NAMES[4],
                        units(cfg.dim, b"s ").fixed(cfg.dim_to.into(), 0).push(b"%"),
                    ),
                },
            ]
        }
        Panel::Limits => {
            help = if c.edit == 0 {
                "< > pages  OK edit"
            } else {
                "< > set  OK next  BACK"
            };
            let state = if !cfg.limits.any() {
                b"OFF" as &[u8]
            } else if s.over() {
                b"OVER" as &[u8]
            } else {
                b"OK" as &[u8]
            };
            let row = |i: usize| {
                let trace = Limits::ROWS[i];
                cfg.limits
                    .get(trace)
                    .map_or_else(|| units(0, b""), |value| limit(trace, value))
            };
            [
                ("LIMITS", Label::starting(state)),
                ("Max volts", row(0)),
                ("Max amps", row(1)),
                ("Max watts", row(2)),
                ("Warnings", Label::number(s.warnings.into(), 0)),
            ]
        }
    };
    let active = match c.panel {
        Panel::Settings => c.edit.checked_sub(1).map(|row| usize::from(row).min(4)),
        Panel::Limits => Some(c.edit.into()),
        _ => Some(0),
    };
    table(target, header, &rows, active, VALUE_WIDTH, help);
}

/// The resistance before the meter, beside the one saved to compare with.
#[inline(never)]
fn cable<D: Target>(target: &mut D, header: &Header<'_>, now: &Droop, saved: u16) {
    let ohms = |mohm: u16| Label::number(mohm.into(), 0).push(b"mOhm");
    let known = now.mohm();
    let fit = now.fit();
    let rows = [
        (
            "CABLE",
            match (known, fit) {
                (Some(mohm), _) => ohms(mohm),
                (None, Some(_)) => Label::starting(b"UNCLEAR"),
                (None, None) => Label::starting(b"VARY LOAD"),
            },
        ),
        (
            "At 3A",
            known.map_or_else(missing, |mohm| {
                Label::starting(b"-")
                    .fixed(u32::from(mohm) * 3, 3)
                    .push(b"V")
            }),
        ),
        (
            "Load",
            Label::new()
                .hundredths(now.load[0].into())
                .push(b"-")
                .hundredths(now.load[1].into())
                .push(b"A"),
        ),
        (
            "Fit",
            fit.map_or_else(missing, |(_, fit)| Label::number(fit, 1).push(b"%")),
        ),
        ("Saved", if saved == 0 { missing() } else { ohms(saved) }),
    ];
    let help = if known.is_some() {
        "< > pages  hold OK save"
    } else {
        "< > pages  BACK exit"
    };
    table(target, header, &rows, Some(0), VALUE_WIDTH, help);
}

/// What the saved recording adds up to, as in its workbook.
#[inline(never)]
pub fn csv_summary<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    of: &firmware_core::xlsx::Summary,
) {
    draw_header(target, header);
    let three = |[mv, ma, mw, _]: [u32; 4]| {
        Label::new()
            .hundredths(mv)
            .push(b"V ")
            .hundredths(ma)
            .push(b"A ")
            .watts(mw)
            .push(b"W")
    };
    let rows = [
        ("SUMMARY", Label::new().duration(u64::from(of.last) * 1000)),
        ("Charge", Label::number(of.charge / 100, 1).push(b"mAh")),
        ("Energy", Label::number(of.energy, 3).push(b"Wh")),
        (
            "Battery",
            Label::starting(b"~")
                .fixed(of.battery(), 0)
                .push(b"mAh 85% 3.7V"),
        ),
        ("Max", three(of.highest)),
        ("Mean", three(of.average)),
    ];
    // Twenty characters beside the shortest names.
    table(target, header, &rows, Some(0), 180, "OK/BACK options");
}

fn missing() -> Label {
    Label::starting(b"--")
}

pub(super) fn interval<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    data: &Frozen,
    pos: Cursors,
    trace: GraphTrace,
) {
    let v = data.interval(pos);
    let avg = (v.area + u64::from(v.valid_ms / 2)).checked_div(u64::from(v.valid_ms));
    let duration = |ms| Label::number(ms, 3).push(b"s");
    let estimate = |unit| {
        avg.map_or_else(missing, |_| {
            Label::new().fixed_u64((v.area + 1800) / 3600, 3).push(unit)
        })
    };
    let last = match trace {
        GraphTrace::Power => ("Est energy", estimate(b"mWh" as &[u8])),
        GraphTrace::Current => ("Est charge", estimate(b"mAh")),
        GraphTrace::Voltage => (
            "B",
            data.value(pos.b.into())
                .map_or_else(missing, |v| Label::number(v, 3).push(b"V")),
        ),
    };
    let rows = [
        ("A/B EST", Label::starting(trace.label().as_bytes())),
        ("Span", duration(v.span_ms)),
        ("With data", duration(v.valid_ms)),
        (
            "Mean",
            avg.map_or_else(missing, |a| {
                Label::new().fixed_u64(a, 3).push(trace.unit().as_bytes())
            }),
        ),
        last,
    ];
    table(
        target,
        header,
        &rows,
        Some(0),
        VALUE_WIDTH,
        "< > move B  BACK plot",
    );
}

/// Room for a value beside the longest names, in pixels.
const VALUE_WIDTH: usize = 123;

#[inline(never)]
fn table<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    rows: &[(&str, Label)],
    active_row: Option<usize>,
    room: usize,
    help: &str,
) {
    let pitch = 80 / (rows.len() as i32 - 1);
    for (i, (name, v)) in rows.iter().enumerate() {
        let y = 35 + pitch * i as i32;
        let active = active_row == Some(i);
        text(
            target,
            &BOLD,
            name,
            Point::new(LEFT, y),
            HorizontalAlignment::Left,
            if active { YELLOW } else { MUTED },
        );
        text(
            target,
            fit_text(v.len, room),
            v.as_str(),
            Point::new(RIGHT, y),
            HorizontalAlignment::Right,
            if active { YELLOW } else { WHITE },
        );
    }
    hint(target, header, help);
}
/// The bottom line in red, for what needs attention now.
fn red_line<D: Target>(target: &mut D, message: &str) {
    fill(
        target,
        Rectangle::new(Point::new(0, 119), Size::new(240, 16)),
        Rgb565::RED,
    );
    text(
        target,
        &BOLD,
        message,
        Point::new(LEFT, 132),
        HorizontalAlignment::Left,
        WHITE,
    );
}
/// The sensor bus closed: no reading comes until the meter loses power.
pub fn sensor_alert<D: Target>(target: &mut D) {
    red_line(target, "SENSOR STOPPED - REPLUG");
}
/// The bottom line while a reading is over its limit, and shortly after.
pub fn limit_alert<D: Target>(target: &mut D, warning: Warning) {
    let message = Label::starting(b"OVER ")
        .push(limit(warning.trace, warning.limit).as_str().as_bytes())
        .push(b"  PEAK ")
        .fixed(warning.peak, 3)
        .push(warning.trace.unit().as_bytes());
    red_line(target, message.as_str());
}
pub fn alert<D: Target>(target: &mut D, pause: bool) {
    target
        .fill_solid(
            &Rectangle::new(Point::new(0, 119), Size::new(240, 16)),
            Rgb565::BLACK,
        )
        .ok();
    text(
        target,
        &BOLD,
        if pause {
            "CHARGE DONE?  PAUSED"
        } else {
            "CHARGE COMPLETE?"
        },
        Point::new(LEFT, 132),
        HorizontalAlignment::Left,
        YELLOW,
    );
}
