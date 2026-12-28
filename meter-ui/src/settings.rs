use super::overview::OVERVIEW_HEIGHT;
use super::pd_triggers::value_box;
use super::*;
use firmware_core::buttons::{SettingsFocus, ShortcutPage};
use firmware_core::calibration::{Calibration, Quantity, Step, Wizard};
use firmware_core::settings::{BRIGHTNESS_PERCENT, Item, Rotation, Settings};

// The rows end by y=115 and leave the footer clear.
const LAST_BASELINE: i32 = 115;
const _: () = assert!(LAST_BASELINE + 4 < HINT_BASELINE - 10);

/// A frame `height` tall round the capitals on `baseline`.
fn row_frame(left: i32, baseline: i32, width: u32, height: u32) -> Rectangle {
    Rectangle::new(
        Point::new(left, baseline - 5 - height as i32 / 2),
        Size::new(width, height),
    )
}

/// The frame round a settings value while Left/Right change it.
fn value_frame<D: Target>(target: &mut D, left: i32, baseline: i32, height: u32) {
    rounded_outline(
        target,
        row_frame(left, baseline, 78, height),
        CORNER,
        YELLOW,
    );
}

/// Snapshots can only come from the full firmware.
pub fn draw_settings<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    settings: Settings,
    focus: SettingsFocus,
    save_status: firmware_core::settings::SaveStatus,
    reset_hold: u8,
) {
    draw_settings_for::<true>(target, header, settings, focus, save_status, reset_hold, 0);
}

/// Draw the same rows the button task navigates in this build.
#[inline(never)]
pub fn draw_settings_for<const LOGS: bool>(
    target: &mut impl Target,
    header: &Header<'_>,
    settings: Settings,
    focus: SettingsFocus,
    save_status: firmware_core::settings::SaveStatus,
    // The reset hold's progress over the calibration row, out of
    // [`RESET_STEPS`].
    reset_hold: u8,
    // Sectors a CSV recording can use, for how long it may last.
    #[cfg_attr(feature = "charging-logs", allow(unused_variables))] csv_usable: usize,
) {
    if !LOGS && let SettingsFocus::Shortcuts(page) = focus {
        shortcuts(target, page);
        return;
    }
    if let Some(snapshot) = target.snapshot() {
        values::record_settings(snapshot, settings, focus, save_status, reset_hold);
    }
    draw_header(target, header);
    // Rows, their cursor and their values share one face.
    let row_font = &BOLD;
    let rows = Item::rows(LOGS);
    let pitch = (LAST_BASELINE - SETTINGS_BASELINE) / (rows.len() as i32 - 1);
    // Six rows are 16 px apart. Lite's seven are 13, which a frame overlaps
    // only where the next row has no ink.
    let height = if rows.len() > 6 { 14 } else { 16 };
    for (index, &item) in rows.iter().enumerate() {
        let baseline = SETTINGS_BASELINE + index as i32 * pitch;
        let selected = item == focus.row();
        if selected && item == Item::Calibration {
            sweep(target, row_frame(4, baseline, 232, height), reset_hold);
        }
        if selected {
            // Dim while its value is being changed, which then takes the
            // highlight.
            rounded_outline(
                target,
                row_frame(4, baseline, 232, height),
                CORNER,
                if focus == SettingsFocus::Row(item) {
                    YELLOW
                } else {
                    RULE
                },
            );
            text(
                target,
                row_font,
                ">",
                Point::new(LEFT, baseline),
                HorizontalAlignment::Left,
                YELLOW,
            );
        }
        let name = match item {
            Item::Brightness => "BRIGHTNESS",
            Item::Rotation => "ROTATION",
            Item::EnergyMemory => "ENERGY MEMORY",
            Item::TimerMode => "TIMER",
            Item::CsvInterval => "CSV EVERY",
            Item::Calibration => "CALIBRATION",
            Item::ChargingLogs => "CHARGING LOGS",
            Item::Shortcuts => "SHORTCUTS",
        };
        text(
            target,
            row_font,
            name,
            Point::new(LEFT + 14, baseline),
            HorizontalAlignment::Left,
            if selected { WHITE } else { MUTED },
        );
        match item {
            Item::Brightness => brightness_bars(
                target,
                baseline,
                height,
                settings.brightness_step(),
                focus == SettingsFocus::Brightness,
            ),
            Item::Rotation => {
                let editing = focus == SettingsFocus::Rotation;
                if editing {
                    value_frame(target, 154, baseline, height);
                }
                let value = match settings.rotation {
                    Rotation::Auto => "AUTO",
                    Rotation::Normal => "NORMAL",
                    Rotation::Flipped => "FLIPPED",
                };
                text(
                    target,
                    row_font,
                    value,
                    Point::new(193, baseline),
                    HorizontalAlignment::Center,
                    if selected { YELLOW } else { MUTED },
                );
            }
            Item::EnergyMemory => {
                if focus == SettingsFocus::EnergyMemory {
                    value_frame(target, 154, baseline, height);
                }
                text(
                    target,
                    row_font,
                    settings.energy_memory.label(),
                    Point::new(193, baseline),
                    HorizontalAlignment::Center,
                    if selected { YELLOW } else { MUTED },
                );
            }
            Item::TimerMode => {
                if focus == SettingsFocus::TimerMode {
                    value_frame(target, 154, baseline, height);
                }
                text(
                    target,
                    row_font,
                    settings.timer_mode.label(),
                    Point::new(193, baseline),
                    HorizontalAlignment::Center,
                    if selected { YELLOW } else { MUTED },
                );
            }
            Item::CsvInterval => {
                if focus == SettingsFocus::CsvInterval {
                    value_frame(target, 154, baseline, height);
                }
                let value = settings.csv_interval.label();
                #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
                let auto = Label::starting(b"AUTO ").push(value.as_bytes());
                #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
                let value = if settings.lab.auto_csv {
                    auto.as_str()
                } else {
                    value
                };
                text(
                    target,
                    row_font,
                    value,
                    Point::new(193, baseline),
                    HorizontalAlignment::Center,
                    if selected { YELLOW } else { MUTED },
                );
            }
            Item::Calibration => {
                text(
                    target,
                    row_font,
                    if settings.calibration == Calibration::default() {
                        "FACTORY"
                    } else {
                        "CUSTOM"
                    },
                    Point::new(193, baseline),
                    HorizontalAlignment::Center,
                    if selected { YELLOW } else { MUTED },
                );
            }
            Item::Shortcuts => {
                text(
                    target,
                    row_font,
                    ">",
                    Point::new(RIGHT - 7, baseline),
                    HorizontalAlignment::Right,
                    CYAN,
                );
            }
            Item::ChargingLogs => {}
        }
    }
    // A failed save takes priority over the button hint.
    let warning = match save_status {
        firmware_core::settings::SaveStatus::Saved => None,
        firmware_core::settings::SaveStatus::NoSpace => Some("SETTINGS AREA FULL"),
        firmware_core::settings::SaveStatus::WriteFailed => Some("SETTINGS WRITE FAILED"),
    };
    if let Some(warning) = warning {
        text(
            target,
            fit_text(warning.len(), (RIGHT - LEFT) as usize),
            warning,
            Point::new(LEFT, HINT_BASELINE),
            HorizontalAlignment::Left,
            ORANGE,
        );
        return;
    }
    #[cfg(not(feature = "charging-logs"))]
    let lasts;
    hint(
        target,
        header,
        match focus {
            // It goes by the same readings as the end of charge.
            #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
            SettingsFocus::CsvInterval if settings.lab.auto_csv && settings.lab.end == 0 => {
                "OK done  set STATS End below"
            }
            #[cfg(not(feature = "charging-logs"))]
            SettingsFocus::CsvInterval => {
                let seconds = (csv_usable * firmware_core::csv_lite::ROWS_PER_SECTOR) as u32
                    * u32::from(settings.csv_interval.seconds());
                lasts = Label::starting(b"OK done  lasts up to ")
                    .fixed(seconds / 3600, 0)
                    .push(b"h")
                    .fixed(seconds / 60 % 60, 0)
                    .push(b"m");
                lasts.as_str()
            }
            SettingsFocus::Brightness => "< > dimmer/brighter  OK done",
            SettingsFocus::Rotation => "< > rotation  OK done",
            SettingsFocus::EnergyMemory => "OK done  shorter = more wear",
            SettingsFocus::TimerMode => "< > elapsed/active  OK done",
            SettingsFocus::Row(Item::Calibration) => "OK calibrate  hold OK reset",
            SettingsFocus::Row(Item::ChargingLogs | Item::Shortcuts) => "OK open  BACK exit",
            _ => "< > row  OK edit  BACK exit",
        },
    );
}

// All hints are ASCII, using the same arrows as the rest of the UI.
// Live and power-on chords are intentionally on separate pages.
fn shortcuts<D: Target>(target: &mut D, page: ShortcutPage) {
    use ShortcutPage::*;
    let (title, rows) = match page {
        Graph => (
            "GRAPH LIVE   HOLD 0.5s",
            [
                ("< + >", "Start / stop CSV"),
                ("OK + <", "Saved CSV"),
                ("OK + >", "History"),
                #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
                ("OK x2", "DETAIL 10/30/60"),
                #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
                ("Tap OK", "Trace / time"),
            ],
        ),
        Cursors => (
            "GRAPH   CURSORS",
            [
                ("Tap OK", "Open selector"),
                ("Hold OK", "Set cursor A"),
                ("< >", "Move cursor"),
                #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
                ("B hold OK", "A/B stats"),
                #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
                ("OK", "Set B / finish"),
            ],
        ),
        History => (
            "HIST   OK + > ON GRAPH",
            [
                ("< >", "Pan"),
                ("Hold arrow", "Pan faster"),
                ("OK", "Zoom"),
                ("Hold OK", "Cursors A/B"),
            ],
        ),
        Csv => (
            "CSV   OK + < ON GRAPH",
            [
                ("< >", "Power / V / A"),
                #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
                ("Hold OK", "Sum / PC / erase"),
                #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
                ("BACK", "Live graph"),
                ("REC", "See CSV EVERY"),
                ("Power off", "Keeps CSV"),
            ],
        ),
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        Stats => (
            "STATS   OK FOR DIPS",
            [
                ("< >", "Cycle pages"),
                ("Hold OK", "Clear session"),
                ("Events OK", "Pick / jump"),
                ("DIPS + <", "Cable, night"),
            ],
        ),
        #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
        Stats => (
            "STATS   VOLTAGE DIPS",
            [
                ("OK", "Open DIPS"),
                ("Hold OK", "Reset in DIPS"),
                ("BACK", "Return to stats"),
                ("< >", "Change tab"),
            ],
        ),
        Resets => (
            "RESET   HOLD OK 1.2s",
            [
                ("Overview", "Clear peaks"),
                ("Energy", "Clear totals"),
                ("Live graph", "Clear history"),
                ("Calibration", "Factory values"),
            ],
        ),
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        Ripple => (
            "RIPPLE   OK TO STEP",
            [
                ("1 / 2 / 3", "Time / Y / run"),
                ("4 / 5", "Edge / mV"),
                ("6 SINGLE", "< run  > arm"),
                ("Hold OK", "Reset in menu"),
            ],
        ),
        #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
        Ripple => (
            "RIPPLE   CONTROLS",
            [
                ("OK x1 / x2", "Time / scale"),
                ("3rd OK", "Run / hold"),
                ("< >", "Change value"),
                ("Hold OK", "Reset in menu"),
            ],
        ),
        Fft => (
            "FFT   WHILE RUNNING",
            [
                ("OK", "Average"),
                ("2nd OK", "Peak hold"),
                ("< >", "Change value"),
                ("Hold OK", "Clear AVG / PK"),
            ],
        ),
        Info if cfg!(feature = "pd-only") => (
            "HOLD 0.5s  SINK NO LOAD",
            [
                ("Charger OK", "Refresh PD"),
                ("OK + <", "5A test"),
                ("Cable OK", "Read e-marker"),
                ("PD page OK", "Port check"),
            ],
        ),
        Info => (
            "INFO   HOLD OK 0.5s",
            [
                ("ON / SINK", "No load"),
                ("Charger", "Scan voltages"),
                ("Cable", "Read e-marker"),
                ("PD session", "Port check"),
            ],
        ),
        Usb => (
            "AT USB PLUG-IN ONLY",
            [
                ("5V PC", "OFF / no load"),
                ("< + >", "Export CSV"),
                ("OK + >", "Erase prompt"),
                ("BACK + OK", "Bootloader"),
            ],
        ),
    };
    let counter = Label::number(page as u32 + 1, 0)
        .push(b"/")
        .fixed(ShortcutPage::ALL.len() as u32, 0);
    text(
        target,
        &BOLD,
        "SHORTCUTS",
        Point::new(LEFT, TITLE_BASELINE),
        HorizontalAlignment::Left,
        YELLOW,
    );
    text(
        target,
        &BOLD,
        counter.as_str(),
        Point::new(RIGHT, TITLE_BASELINE),
        HorizontalAlignment::Right,
        CYAN,
    );
    rule(target, HEADER_RULE_Y);
    let accent = if matches!(page, Resets | Usb | Info) {
        ORANGE
    } else {
        GREEN
    };
    text(
        target,
        &BOLD,
        title,
        Point::new(LEFT, 38),
        HorizontalAlignment::Left,
        accent,
    );
    for (i, (key, action)) in rows.into_iter().enumerate() {
        let y = 57 + i as i32 * 18;
        text(
            target,
            &BOLD,
            key,
            Point::new(LEFT, y),
            HorizontalAlignment::Left,
            CYAN,
        );
        text(
            target,
            &BOLD,
            action,
            Point::new(RIGHT, y),
            HorizontalAlignment::Right,
            WHITE,
        );
    }
    hint(target, &Header::Settings, "<> page  OK next  BACK exit");
}

/// Calibration page: the step's title and what to do, then the steps.
const CALIBRATION_TITLE: i32 = 40;
const CALIBRATION_DETAIL: i32 = 56;
/// The entry box, under the instruction, and the live reading under it.
const CALIBRATION_BOX: Rectangle =
    Rectangle::new(Point::new(4, 64), Size::new(150, OVERVIEW_HEIGHT));
const CALIBRATION_LIVE: i32 = 104;

/// The calibration steps: the zero step shows the live current; the
/// current and voltage steps an entry box starting at this meter's
/// average, with the live reading under it. A refusal shows in orange.
#[inline(never)]
pub fn draw_calibration<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    wizard: &Wizard,
    live: Option<Reading>,
) {
    if let Some(snapshot) = target.snapshot() {
        control_values::record_calibration(snapshot, wizard, live);
    }
    draw_header(target, header);
    let (title, detail, (unit, color), hint_text) = match wizard.step {
        Step::Zero => (
            "1/3  ZERO CURRENT",
            "Unplug the load, keep the power on",
            ("A", AMPS),
            "hold OK zero  OK skip",
        ),
        Step::Entry {
            quantity: Quantity::Current,
            ..
        } => (
            "2/3  CURRENT",
            "Steady load: enter your meter's amps",
            ("A", AMPS),
            "< > set  OK next  BACK exit",
        ),
        Step::Entry {
            quantity: Quantity::Voltage,
            ..
        } => (
            "3/3  VOLTAGE",
            "Enter your meter's volts",
            ("V", VOLTS),
            "< > set  OK save  BACK exit",
        ),
    };
    text(
        target,
        &BOLD,
        title,
        Point::new(LEFT, CALIBRATION_TITLE),
        HorizontalAlignment::Left,
        YELLOW,
    );
    text(
        target,
        &PLAIN,
        detail,
        Point::new(LEFT, CALIBRATION_DETAIL),
        HorizontalAlignment::Left,
        WHITE,
    );
    let live_value = |reading: Reading| match wizard.step {
        Step::Entry {
            quantity: Quantity::Voltage,
            ..
        } => reading.mv,
        _ => reading.ma.unsigned_abs(),
    };
    let entered = match wizard.step.entered() {
        Some(value) => Label::number(value, 3),
        None if wizard.step == Step::Zero => match live {
            Some(reading) => Label::number(live_value(reading), 3),
            None => Label::starting(b"-.---"),
        },
        None => Label::starting(b"-.---"),
    };
    let editing = wizard.step != Step::Zero;
    value_box(
        target,
        CALIBRATION_BOX,
        if editing { "YOUR METER" } else { "THIS METER" },
        entered,
        unit,
        color,
        editing,
    );
    if editing {
        let now = match live {
            Some(reading) => Label::starting(b"This meter now ")
                .fixed(live_value(reading), 3)
                .push(unit.as_bytes()),
            None => Label::starting(b"This meter now -.---").push(unit.as_bytes()),
        };
        text(
            target,
            &PLAIN,
            now.as_str(),
            Point::new(LEFT, CALIBRATION_LIVE),
            HorizontalAlignment::Left,
            MUTED,
        );
    }
    if let Some(refusal) = wizard.refusal {
        text(
            target,
            &PLAIN,
            refusal.message(),
            Point::new(LEFT, STATUS_BASELINE),
            HorizontalAlignment::Left,
            ORANGE,
        );
    }
    hint(target, header, hint_text);
}

/// One bar per brightness level, rising left to right, lit up to `step`;
/// framed while being changed.
fn brightness_bars<D: Target>(
    target: &mut D,
    baseline: i32,
    height: u32,
    step: usize,
    editing: bool,
) {
    let left = 159;
    if editing {
        value_frame(target, left - 5, baseline, height);
    }
    let tallest = height as usize - 2;
    let bottom = row_frame(0, baseline, 1, height).bottom_right().unwrap().y;
    let top = BRIGHTNESS_PERCENT.len() - 1;
    for index in 0..=top {
        // The tallest just fits inside the frame.
        let height = (2 + (tallest - 2) * index / top) as u32;
        let color = if index <= step { YELLOW } else { RULE };
        fill(
            target,
            Rectangle::new(
                Point::new(left + 12 * index as i32, bottom - height as i32),
                Size::new(9, height),
            ),
            color,
        );
    }
}
