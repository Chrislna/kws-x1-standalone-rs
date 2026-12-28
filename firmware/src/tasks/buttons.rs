//! Debounced button polling, navigation state machine and settings persistence.

use core::sync::atomic::Ordering;

use embassy_time::{Instant, Timer};
use firmware_core::buttons::{self as button_logic, Detail, Page, Tab};
use firmware_core::settings::{
    AfcFindings, FcpFindings, NextBoot, QcFindings, ScpFindings, Screen,
};
use hc32f460_hal::gpio::InputPin;

#[cfg(feature = "cable-log")]
use crate::flash_log;
use crate::panel::Orientation;
use crate::tasks::screen_orientation;
use crate::{
    BUTTON_GAP_MS, BUTTON_STATE, CABLE_ASKED, DETAIL_VIEW, METER_MEAN, ORIENTATION, PD_COMMANDS,
    PD_OBSERVATION, QC_STATUS, SETTINGS_SAVE, WindowPeak, qc_drive, settings_store,
    single_wire_drive,
};

/// The raw pressed mask, bit `n` for `PINS[n]`.
fn pressed(inputs: &[InputPin; 4]) -> u8 {
    inputs.iter().enumerate().fold(0u8, |mask, (index, pin)| {
        mask | (u8::from(pin.is_low()) << index)
    })
}

/// Raw samples with their time in ms, for `button_task`: 160 ms of them. A
/// longer stall loses samples, not the buttons' final state.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
static SAMPLES: embassy_sync::channel::Channel<
    embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex,
    (u32, u8),
    16,
> = embassy_sync::channel::Channel::new();

/// Samples the buttons above thread mode, on the PD session's executor. A frame
/// draw takes up to 42 ms without a break; the samples taken meanwhile wait in
/// `SAMPLES`, so the debounce is over by the time `button_task` runs again.
/// Each sample is four register reads, so it cannot hold up a PD reply.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[embassy_executor::task]
pub async fn sample_task(inputs: [InputPin; 4]) {
    let mut previous = Instant::now();
    let mut gap = WindowPeak::new(&BUTTON_GAP_MS);
    loop {
        let now = Instant::now();
        gap.add(now, now.duration_since(previous).as_millis() as u32);
        previous = now;
        let _ = SAMPLES.try_send((now.as_millis() as u32, pressed(&inputs)));
        Timer::after_millis(u64::from(button_logic::POLL_MS)).await;
    }
}

/// Longest time from a button's edge to what it does, for KEY-FRAME: past it the
/// change comes from a hold.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
const KEY_EDGE_MS: u32 = 100;

/// Navigation is retained even when a press and release both finish during
/// a frame. Only a potential settings rollover waits for display/I2C idle.
#[embassy_executor::task]
pub async fn button_task(
    #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))] inputs: [InputPin; 4],
    mut store: settings_store::Store,
    saved: firmware_core::settings::Settings,
    // What the previous boot asked this one to be, and the screen it opens on.
    requested: NextBoot,
    resume: Option<Screen>,
) {
    // `pd-boot-diagnostic`: open on the PD page so the state before a
    // source Hard Reset is on screen (docs/SAFETY.md).
    // `cable-log`: a panic/fault/hang record from the previous boot opens the
    // PD page, which shows it, so no navigation is needed after a freeze.
    #[cfg(feature = "cable-log")]
    let fatal = flash_log::LAST
        .lock(|cell| cell.get())
        .and_then(|last| last.record)
        .is_some_and(|record| record.error >= flash_log::PANIC);
    #[cfg(not(feature = "cable-log"))]
    let fatal = false;
    type Navigation = button_logic::Navigation<{ crate::CHARGING_LOGS }>;
    let mut navigation = if cfg!(feature = "pd-boot-diagnostic") || fatal {
        Navigation::for_build(Page::Groups(Tab::detail(Detail::Pd)), saved)
    } else if let Some(screen) = resume {
        Navigation::for_build(Page::resume(screen, requested.silent()), saved)
    } else {
        Navigation::for_build(Page::default(), saved)
    };
    navigation.after_charger_boot(requested);
    let input_sender = BUTTON_STATE.sender();
    let mut release = QC_STATUS.anon_receiver();
    let mut orientation_updates = ORIENTATION.anon_receiver();
    let mut sensed_rotation = Orientation::Normal;
    let mut rotation = saved.rotation;
    // A PD restart must not race a legacy transaction or line shutdown.
    let mut restart_pending = false;
    let mut log_enabled = saved.log_enabled;
    #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
    let mut previous = Instant::now();
    #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
    let mut gap = WindowPeak::new(&BUTTON_GAP_MS);
    // The last raw mask and when it changed.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    let mut edge = (0, 0);
    loop {
        #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
        let mut raw = {
            let now = Instant::now();
            gap.add(now, now.duration_since(previous).as_millis() as u32);
            previous = now;
            pressed(&inputs)
        };
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        let (sampled_at, mut raw) = SAMPLES.receive().await;
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        if raw != edge.0 {
            edge = (raw, sampled_at);
        }
        if let Some(tilted) = orientation_updates.try_changed() {
            sensed_rotation = tilted;
        }
        // The arrows follow the screen: turned over, the viewer's left button
        // is the Right one.
        if screen_orientation(rotation, sensed_rotation) == Orientation::Inverted {
            raw = button_logic::swap_arrows(raw);
        }
        // Selecting needs a sink session that has received the charger's offer.
        let (selectable, pass, listening, testing, silent, settled, switching) = PD_OBSERVATION
            .lock(|cell| {
                let obs = cell.borrow();
                (
                    obs.spr.is_some() && obs.capabilities.is_some(),
                    obs.pc13_high == Some(true),
                    obs.listen.is_some(),
                    obs.cable_test,
                    obs.quick_charge && obs.phase == crate::pd::Phase::Hold,
                    obs.silent_settled,
                    obs.quick_charge && obs.phase == crate::pd::Phase::Negotiating,
                )
            });
        navigation.set_selectable(selectable);
        navigation.set_passthrough(pass);
        navigation.set_cable_test(listening, testing);
        let status = if cfg!(feature = "pd-only") {
            None
        } else {
            QC_STATUS.try_get()
        };
        // Keep the request across the charger's PD retries. Once D− entry
        // succeeds, a new attachment must not repeat this standalone probe.
        let reading = matches!(
            status,
            Some(
                qc_drive::Status::Scp(_, single_wire_drive::Status::Reading)
                    | qc_drive::Status::Fcp(_, single_wire_drive::Status::Reading)
                    | qc_drive::Status::Afc(_, single_wire_drive::Status::Reading)
            )
        );
        navigation.set_silent(silent, settled || reading);
        if let Some((_, view)) = DETAIL_VIEW.try_get() {
            navigation.set_list_end(view.end);
        }
        navigation.set_mean(METER_MEAN.try_get().flatten());
        // The scan's Quick Charge part ends with the probe's result.
        let scan_end = match status {
            Some(qc_drive::Status::Detected(report)) => {
                navigation.finish_probe(report);
                navigation.finish_scan(QcFindings::Detected(report))
            }
            Some(qc_drive::Status::Failed(failure)) => {
                navigation.fail_probe();
                navigation.finish_scan(QcFindings::Failed(failure))
            }
            Some(qc_drive::Status::Scp(
                attempt,
                single_wire_drive::Status::Detected(single_wire_drive::Adapter::Scp(adapter)),
            )) => {
                navigation.set_scp_adapter(attempt, adapter);
                navigation.finish_scp(attempt, ScpFindings::Confirmed)
            }
            Some(qc_drive::Status::Fcp(
                attempt,
                single_wire_drive::Status::Detected(single_wire_drive::Adapter::Fcp(adapter)),
            )) => navigation.finish_fcp(attempt, FcpFindings::detected(adapter), Some(adapter)),
            Some(qc_drive::Status::Fcp(attempt, single_wire_drive::Status::Failed(failure))) => {
                navigation.fail_fcp_output(attempt);
                navigation.finish_fcp(
                    attempt,
                    if failure.absent() {
                        FcpFindings::Absent
                    } else {
                        FcpFindings::Unverified
                    },
                    None,
                )
            }
            Some(qc_drive::Status::Afc(
                attempt,
                single_wire_drive::Status::Detected(single_wire_drive::Adapter::Afc(_)),
            )) => navigation.finish_afc(attempt, AfcFindings::Detected),
            Some(qc_drive::Status::Afc(attempt, single_wire_drive::Status::AfcScanned(report))) => {
                navigation.finish_afc(attempt, AfcFindings::Scanned(report))
            }
            Some(qc_drive::Status::Afc(attempt, single_wire_drive::Status::Failed(failure))) => {
                navigation.fail_afc_output(attempt);
                navigation.finish_afc(
                    attempt,
                    if failure.absent() {
                        AfcFindings::Absent
                    } else {
                        AfcFindings::Unverified
                    },
                )
            }
            Some(qc_drive::Status::Scp(attempt, single_wire_drive::Status::Failed(failure))) => {
                navigation.fail_scp_output(attempt);
                navigation.finish_scp(
                    attempt,
                    if failure.absent() {
                        ScpFindings::Absent
                    } else {
                        ScpFindings::Unverified
                    },
                )
            }
            _ => None,
        };
        // Once handed off, don't start another trigger during the voltage
        // checks. A failed restart leaves navigation and snapshots available.
        #[cfg(not(feature = "charging-logs"))]
        navigation.set_history_limit(super::HISTORY_LIMIT.load(Ordering::Relaxed));
        #[cfg(not(feature = "charging-logs"))]
        navigation.set_auto_fast(super::AUTO_FAST.load(Ordering::Relaxed));
        #[cfg(not(feature = "charging-logs"))]
        navigation.set_auto_seconds(super::AUTO_SECONDS.load(Ordering::Relaxed));
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        {
            navigation.event_target = super::EVENT_TARGET.lock(|shared| shared.get());
            navigation.csv_ready = super::CSV_READY.load(Ordering::Relaxed);
            navigation.csv_other = super::CSV_OTHER.load(Ordering::Relaxed);
            navigation.cable = super::CABLE.load(Ordering::Relaxed);
        }
        let (input, command) =
            navigation.update(if restart_pending || switching { 0 } else { raw });
        let command = scan_end.or(command);
        rotation = input.settings.rotation;
        let log_changed = crate::CHARGING_LOGS && log_enabled != input.settings.log_enabled;
        log_enabled = input.settings.log_enabled;
        // Save once editing finishes, or before a restart. The recording
        // shortcut saves its own switch even while another value is being edited.
        let restart = command == Some(firmware_core::buttons::PdCommand::Restart);
        restart_pending |= restart;
        let save_settings = !input.editing() || restart_pending;
        if save_settings || log_changed {
            let settings = if save_settings {
                input.settings
            } else {
                store.with_log_enabled(log_enabled)
            };
            // Take the display first so a slow frame never holds the I2C
            // lease. Ordinary appends don't wait for either peripheral.
            let idle = if store.may_erase(settings) {
                Some((crate::panel::pause().await, crate::bus::I2C3.lock().await))
            } else {
                None
            };
            store.save(settings);
            drop(idle);
            SETTINGS_SAVE.sender().send_if_modified(|current| {
                let status = store.status();
                let changed = *current != Some(status);
                *current = Some(status);
                changed
            });
        }
        input_sender.send_if_modified(|current| {
            if current.as_ref() == Some(&input) {
                return false;
            }
            #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
            {
                // The pressed mask itself is not on screen.
                let shown = current.as_ref().is_none_or(|old| {
                    button_logic::Input {
                        pressed: input.pressed,
                        ..*old
                    } != input
                });
                if shown && sampled_at.wrapping_sub(edge.1) < KEY_EDGE_MS {
                    super::KEY_AT.store(edge.1.max(1), Ordering::Relaxed);
                }
                // Wakes the meter task, which shares this executor: it looks
                // only once this task waits again, with the new state in place.
                super::INPUT_CHANGED.signal(());
            }
            *current = Some(input);
            true
        });
        if restart && !cfg!(feature = "pd-only") {
            // Discard any status from before withdrawing the trigger, even
            // one sent while saving settings. A cached Off may be stale.
            release.try_get();
        }
        let command = if restart_pending {
            // Recheck even while waiting for line shutdown. A failed save
            // cancels the restart rather than booting into stale settings.
            if store.status() != settings_store::Status::Saved {
                restart_pending = false;
                None
            } else if !cfg!(feature = "pd-only")
                && release.try_changed() != Some(qc_drive::Status::Off)
            {
                None
            } else {
                restart_pending = false;
                Some(firmware_core::buttons::PdCommand::Restart)
            }
        } else {
            command
        };
        // Only an export asks for this in passthrough, where there is no session
        // to end. The reset must not cut a sensor transfer short.
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        if command == Some(firmware_core::buttons::PdCommand::Restart) && input.passthrough {
            let _bus = crate::bus::I2C3.lock().await;
            cortex_m::peripheral::SCB::sys_reset();
        }
        // Coalesce preview steps, reserve room for Confirm/queries, and never
        // drop Restart; only mark QueryCable once the queue accepts it.
        if let Some(command) = command
            && PD_COMMANDS.send(command)
            && command == firmware_core::buttons::PdCommand::QueryCable
        {
            CABLE_ASKED.store(true, Ordering::Relaxed);
        }
        // `SAMPLES` paces INSTRUMENTS.
        #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
        Timer::after_millis(u64::from(button_logic::POLL_MS)).await;
    }
}
