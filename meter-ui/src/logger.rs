use super::*;
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
use firmware_core::buttons::CsvAction;
use firmware_core::buttons::LogFocus;
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
use firmware_core::charging_log::SECTORS;

#[cfg(not(feature = "charging-logs"))]
pub fn csv_notice<D: Target>(target: &mut D, title: &str, detail: &str) {
    notice(target, title, detail, CYAN);
}

/// A recording just started, with a row `every` so often.
#[cfg(not(feature = "charging-logs"))]
pub fn csv_started<D: Target>(target: &mut D, every: firmware_core::settings::CsvInterval) {
    let message = Label::starting(b"REC CSV  ").push(every.label().as_bytes());
    draw_toast(target, message.as_str());
}

/// In place of the options below while it still records.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
pub fn csv_busy<D: Target>(target: &mut D, header: &Header<'_>) {
    draw_header(target, header);
    notice(target, "RECORDING NOW", "Stop it first with < + >", YELLOW);
    hint(target, header, "BACK");
}

/// What to do with the saved recording, if there is one, and with the other data
/// that leaves it only `usable` sectors.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[inline(never)]
pub fn csv_options<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    picked: CsvAction,
    saved: bool,
    usable: usize,
) {
    draw_header(target, header);
    text(
        target,
        &BOLD,
        if saved {
            "SAVED RECORDING"
        } else {
            "NO SAVED RECORDING"
        },
        Point::new(LEFT, SETTINGS_BASELINE),
        HorizontalAlignment::Left,
        WHITE,
    );
    let other = SECTORS - usable;
    let mut rows = 0;
    for row in CsvAction::ALL {
        if !row.offered(saved, other > 0) {
            continue;
        }
        let label = match row {
            CsvAction::Summary => "SUMMARY",
            CsvAction::Export => "EXPORT TO PC",
            CsvAction::Erase => "ERASE",
            CsvAction::Free => "FREE MEMORY",
        };
        menu_row(target, rows, label, row == picked);
        rows += 1;
    }
    let taken = Label::starting(b"Blocks with other data: ")
        .fixed(other as u32, 0)
        .push(b" of 5");
    const _: () = assert!(SECTORS == 5);
    text(
        target,
        &PLAIN,
        match picked {
            CsvAction::Summary => "mAh, Wh, highest and mean",
            CsvAction::Export => "Restarts as a USB drive",
            CsvAction::Erase => "Makes room for a new one",
            CsvAction::Free => taken.as_str(),
        },
        Point::new(LEFT, SETTINGS_BASELINE + (rows as i32 + 1) * SETTINGS_PITCH),
        HorizontalAlignment::Left,
        MUTED,
    );
    hint(target, header, "<> pick  OK open  BACK");
}

/// Whether to do it; `hold` is how far the answer is. An accepted export is
/// `restarting` until the charger cuts the power or the meter resets.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[inline(never)]
pub fn csv_confirm<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    action: CsvAction,
    restarting: bool,
    hold: u8,
) {
    draw_header(target, header);
    if restarting {
        notice(target, "RESTARTING TO USB", "If it stays, replug", CYAN);
        hint(target, header, "BACK cancel");
        return;
    }
    sweep(
        target,
        Rectangle::new(Point::new(4, 50), Size::new(232, 21)),
        hold,
    );
    let (title, detail, color) = match action {
        CsvAction::Erase => ("ERASE THE RECORDING?", "This cannot be undone", ORANGE),
        CsvAction::Free => ("ERASE OTHER DATA?", "Not a recording. No undo", ORANGE),
        _ => ("EXPORT TO PC?", "On a PC port, output empty", CYAN),
    };
    notice(target, title, detail, color);
    hint(target, header, "hold OK 2s  BACK cancel");
}

/// `stalled`: recording is on but no readings arrive, so nothing is saved.
#[cfg(not(feature = "charging-logs"))]
pub fn csv_recording<D: Target>(target: &mut D, overview: bool, stalled: bool) {
    let color = if stalled { YELLOW } else { Rgb565::RED };
    if overview {
        text(
            target,
            &BOLD,
            if stalled { "NO DATA" } else { "REC" },
            Point::new(RIGHT - 3 * GROUP_DOT_PITCH, TITLE_BASELINE),
            HorizontalAlignment::Right,
            color,
        );
    } else {
        // The narrow header margin keeps live Graph / FFT digits unobstructed.
        fill(
            target,
            Rectangle::new(Point::new(0, 5), Size::new(5, 9)),
            color,
        );
    }
}

pub fn draw_recording_badge<D: Target>(target: &mut D, badge: &str) {
    // Clear of the Overview tab strip on the left and group dots on the right.
    const BADGE_RIGHT: i32 = RIGHT - 3 * GROUP_DOT_PITCH;
    if let Some(snapshot) = target.snapshot() {
        super::values::record_badge(snapshot, badge);
    }
    text(
        target,
        &BOLD,
        badge,
        Point::new(BADGE_RIGHT, TITLE_BASELINE),
        HorizontalAlignment::Right,
        ORANGE,
    );
}

/// The `index`-th choice below a menu's title.
fn menu_row<D: Target>(target: &mut D, index: usize, label: &str, picked: bool) {
    let baseline = SETTINGS_BASELINE + (index as i32 + 1) * SETTINGS_PITCH;
    if picked {
        rounded_outline(
            target,
            Rectangle::new(
                Point::new(4, baseline - 13),
                Size::new(232, SETTINGS_ROW_HEIGHT),
            ),
            CORNER,
            YELLOW,
        );
    }
    text(
        target,
        &ROW,
        label,
        Point::new(LEFT + 14, baseline),
        HorizontalAlignment::Left,
        if picked { WHITE } else { MUTED },
    );
}

#[inline(never)]
pub fn draw_menu<D: Target>(
    target: &mut D,
    header: &Header<'_>,
    focus: LogFocus,
    recording: bool,
    message: &str,
    save: firmware_core::settings::SaveStatus,
    hold: u8,
) {
    draw_header(target, header);
    if focus == LogFocus::Confirm {
        let baseline = SETTINGS_BASELINE + SETTINGS_PITCH;
        sweep(
            target,
            Rectangle::new(
                Point::new(4, baseline - 13),
                Size::new(232, SETTINGS_ROW_HEIGHT),
            ),
            hold,
        );
        text(
            target,
            &ROW,
            "ERASE ALL CHARGING LOGS?",
            Point::new(LEFT, baseline),
            HorizontalAlignment::Left,
            ORANGE,
        );
        text(
            target,
            &PLAIN,
            "Export first. Use OFF/PASS at 5 V.",
            Point::new(LEFT, baseline + SETTINGS_PITCH),
            HorizontalAlignment::Left,
            WHITE,
        );
        hint(target, header, "Hold OK 2s to erase  BACK cancel");
        return;
    }
    text(
        target,
        &BOLD,
        "CHARGING LOGS",
        Point::new(LEFT, SETTINGS_BASELINE),
        HorizontalAlignment::Left,
        WHITE,
    );
    for (i, (row, label)) in [
        (
            LogFocus::Recording,
            if recording {
                "STOP RECORDING"
            } else {
                "START RECORDING"
            },
        ),
        (LogFocus::Clear, "CLEAR LOGS"),
    ]
    .into_iter()
    .enumerate()
    {
        menu_row(target, i, label, row == focus);
    }
    text(
        target,
        &PLAIN,
        message,
        Point::new(LEFT, SETTINGS_BASELINE + 3 * SETTINGS_PITCH),
        HorizontalAlignment::Left,
        CYAN,
    );
    text(
        target,
        &PLAIN,
        if save == firmware_core::settings::SaveStatus::Saved {
            "Hold LEFT + RIGHT to start/stop"
        } else {
            "SETTINGS NOT SAVED"
        },
        Point::new(LEFT, STATUS_BASELINE),
        HorizontalAlignment::Left,
        MUTED,
    );
    hint(target, header, "< > row  OK pick  BACK exit");
}

pub fn draw_boot_notice<D: Target>(target: &mut D, export: Result<(), &str>) {
    match export {
        Ok(()) => notice(
            target,
            "USB LOG EXPORT",
            "Read-only - copy logs to PC",
            CYAN,
        ),
        Err(reason) => notice(target, "USB EXPORT BLOCKED!", reason, Rgb565::RED),
    }
}

/// A short message across the hint line, such as a snapshot's result.
#[inline(never)]
pub fn draw_toast<D: Target>(target: &mut D, message: &str) {
    fill(
        target,
        Rectangle::new(
            Point::new(0, HINT_BASELINE - TOAST_HEIGHT + 2),
            Size::new(u32::from(firmware_core::panel::WIDTH), TOAST_HEIGHT as u32),
        ),
        BLACK,
    );
    text(
        target,
        &BOLD,
        message,
        Point::new(LEFT, HINT_BASELINE),
        HorizontalAlignment::Left,
        ORANGE,
    );
}
/// The toast's band in pixels, enough for the bold font. Chosen.
const TOAST_HEIGHT: i32 = 14;
