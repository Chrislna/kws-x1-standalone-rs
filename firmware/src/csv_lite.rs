//! Lite recording runs only in the meter task. USB export and explicit
//! clearing are separate boots, before any measurement or PD task starts. The
//! INSTRUMENTS build also clears in the meter task ([`Writer::erase`]).
use crate::{
    bus::{I2C3, read_meter},
    flash, framebuffer, ina226, panel,
    render::{self, Canvas, Frame},
    ui,
};
use embassy_time::{Instant, Timer};
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
use firmware_core::{
    buttons::{BACK, GraphFocus, PdCommand},
    csv_lite::Clear,
    settings::NextBoot,
    xlsx::Summary,
};
use firmware_core::{
    charging_log::SECTORS,
    csv_lite::{self as format, Recorder, Status},
};
use hc32f460_hal::gpio::{self, InputPin, Port};

const START: usize = firmware_image::LOGGER_UPPER_END as usize;
const END: usize = START + SECTORS * flash::SECTOR;
const _: () = assert!(
    flash::SECTOR == firmware_core::charging_log::SECTOR && START == 0x64000 && END == 0x6e000
);

fn sectors() -> format::Sectors<'static> {
    // SAFETY: private views into the reserved log sectors. No slice is
    // retained across programming or erase. USB export never starts a writer.
    core::array::from_fn(|i| unsafe {
        core::slice::from_raw_parts((START + i * flash::SECTOR) as *const u8, flash::SECTOR)
    })
}

/// Only called synchronously from the one meter task. No flash references
/// survive this frame or overlap the writer's next sample.
pub fn draw_saved(
    canvas: &mut Canvas<'_>,
    header: &ui::Header<'_>,
    trace: firmware_core::power_history::GraphTrace,
) {
    ui::draw_csv_curve(canvas, header, &format::Disk::new(sectors()), trace);
}

/// The saved curve's options and what they open, or why there are none.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[inline(never)]
pub fn draw_options(
    canvas: &mut Canvas<'_>,
    header: &ui::Header<'_>,
    focus: GraphFocus,
    recording: bool,
    usable: usize,
    input: &firmware_core::buttons::Input,
) {
    let (GraphFocus::Options(trace, _)
    | GraphFocus::Confirm(trace, _)
    | GraphFocus::Summary(trace)) = focus
    else {
        return;
    };
    if recording {
        return ui::logger::csv_busy(canvas, header);
    }
    let saved = format::saved(sectors()).is_some();
    if !saved && usable == SECTORS {
        return draw_saved(canvas, header, trace);
    }
    match focus {
        GraphFocus::Options(_, action) => {
            ui::logger::csv_options(canvas, header, action, saved, usable);
        }
        GraphFocus::Confirm(_, action) => {
            let restarting = input.settings.next_boot == NextBoot::ExportCsv;
            ui::logger::csv_confirm(canvas, header, action, restarting, input.reset_hold);
        }
        _ => match Summary::new(&format::Disk::new(sectors())) {
            Some(summary) => ui::lab::csv_summary(canvas, header, &summary),
            None => draw_saved(canvas, header, trace),
        },
    }
}

fn commit(index: usize, offset: usize, words: [u32; 2]) -> bool {
    if index >= SECTORS || !offset.is_multiple_of(8) || offset > flash::SECTOR - 8 {
        return false;
    }
    let base = START + index * flash::SECTOR;
    // Refuse to claim nonempty sectors or write outside our own header.
    let allowed = if offset == 0 {
        firmware_core::charging_log::sector_free(sectors(), index)
    } else {
        format::owned(sectors()[index], index)
    };
    allowed
        && flash::program_blank(base, base + offset, &words[..1])
        && (words[1] == format::BLANK || flash::program_blank(base, base + offset + 4, &words[1..]))
}

/// Mark a recording that is over, so that a power cut does not resume it. False if
/// that failed.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
fn close() -> bool {
    format::interrupted(sectors()).is_none_or(|i| {
        let base = START + i * flash::SECTOR;
        flash::program_blank(base, base + format::CLOSE_AT, &[format::CLOSED])
    })
}

#[derive(Default)]
pub struct Writer {
    recorder: Recorder,
    toast_until: u64,
    /// [`format::usable`], which reads every sector: kept until that can change.
    usable: Option<usize>,
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    eraser: format::Eraser,
    /// What the toast says about erasing.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    message: Option<&'static str>,
}

impl Writer {
    /// Sectors a recording can use. The ones it has taken are among them, so this
    /// stays the same while it runs.
    pub fn usable(&mut self) -> usize {
        *self.usable.get_or_insert_with(|| format::usable(sectors()))
    }

    #[inline(never)]
    pub fn toggle(&mut self, now: u64, every: firmware_core::settings::CsvInterval) {
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        {
            // A recording started now would be erased with the old one.
            if self.eraser.running() {
                return;
            }
            self.message = self.waiting().then_some("CSV CONTINUES");
        }
        self.recorder.toggle(now, every, sectors());
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        if !self.recording() {
            self.message = None;
        }
        self.toast_until = now + 2500;
    }

    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    pub fn recording(&self) -> bool {
        self.recorder.status == Status::Recording
    }

    /// A recording lost its power and can go on.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    pub fn waiting(&self) -> bool {
        self.recorder.status == Status::Idle && format::interrupted(sectors()).is_some()
    }

    /// There is a saved recording and nothing is using it.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    pub fn ready(&self) -> bool {
        self.idle() && format::saved(sectors()).is_some()
    }

    /// Some sectors hold other data, and nothing is using them.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    pub fn other(&mut self) -> bool {
        self.idle() && self.usable() < SECTORS
    }

    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    fn idle(&self) -> bool {
        !self.recording() && !self.eraser.running()
    }

    /// A confirmed request to erase the saved recording, never a running one, or
    /// the other data.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    pub fn erase(&mut self, now: u64, what: Clear) {
        if self
            .eraser
            .start(now, what, self.recorder.status, sectors())
        {
            self.say(now, "ERASING");
        }
    }

    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    fn say(&mut self, now: u64, message: &'static str) {
        self.message = Some(message);
        self.toast_until = now + 4000;
    }

    /// Erase one sector if it is due. Call it with the panel idle. True when it
    /// is over.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    pub async fn erase_step(&mut self, now: u64) -> bool {
        let what = self.eraser.what();
        let message = match self.eraser.step(now, sectors()) {
            None => return false,
            Some(format::Erase::Sector(i)) => {
                // No I2C transaction may be suspended by the erase.
                let _bus = I2C3.lock().await;
                // One of the five in [START, END), checked just now.
                if flash::erase_idle_sector(START + i * flash::SECTOR) {
                    return false;
                }
                self.eraser = Default::default();
                "ERASE FAILED"
            }
            Some(format::Erase::Done) => {
                self.recorder = Recorder::default();
                match what {
                    Clear::Recording => "RECORDING ERASED",
                    Clear::Other => "MEMORY FREED",
                }
            }
        };
        self.usable = None;
        self.say(now, message);
        true
    }

    pub async fn sample(&mut self, now: u64, mv: u32, ma: u32) -> bool {
        if self.recorder.status != Status::Recording {
            // Stopped since the last reading, or full: as below, to write.
            #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
            if matches!(self.recorder.status, Status::Saved | Status::Full)
                && format::interrupted(sectors()).is_some()
            {
                let _bus = I2C3.lock().await;
                if !close() {
                    self.recorder.status = Status::Failed;
                }
            }
            return false;
        }
        // Between rows a reading only joins the average. To save a row, as
        // with the full logger, the last frame DMA is complete and no I2C
        // transaction can begin during the short word-program operations.
        let _bus = if self.recorder.due(now) {
            Some(I2C3.lock().await)
        } else {
            None
        };
        self.recorder.sample(now, mv, ma, commit);
        if self.recorder.status == Status::Recording {
            return false;
        }
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        {
            self.message = None;
        }
        // A write that failed may have spoiled a sector.
        self.usable = None;
        self.toast_until = now + 4000;
        true
    }

    pub fn overlay(&self, canvas: &mut Canvas<'_>, overview: bool, now: u64) {
        let status = self.recorder.status;
        if status == Status::Recording {
            ui::logger::csv_recording(canvas, overview, self.recorder.stalled(now));
        }
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        if now < self.toast_until
            && let Some(message) = self.message
        {
            return ui::logger::draw_toast(canvas, message);
        }
        if now < self.toast_until {
            ui::logger::draw_toast(
                canvas,
                match status {
                    Status::Idle => "NO SAMPLE",
                    Status::Recording => {
                        return ui::logger::csv_started(canvas, self.recorder.every);
                    }
                    Status::Saved => "CSV SAVED - EXPORT FIRST",
                    Status::Full => "CSV FULL - EXPORT",
                    Status::Occupied => "NO FREE CSV SECTOR",
                    Status::Failed => "CSV WRITE FAILED",
                },
            );
        }
    }
}

/// An export asked from the `menu` works in either slider position: a PC that
/// offers PD gets its session (`main`).
async fn permitted(menu: bool) -> bool {
    let v = read_meter(ina226::BUS_VOLTAGE).await;
    (menu || gpio::read_port(Port::C) & (1 << crate::MODE_SLIDER_PIN) != 0)
        && v.map(ina226::bus_millivolts)
            .is_some_and(|mv| (4400..=5500).contains(&mv))
}

async fn notice(title: &str, detail: &str) -> bool {
    let fb = framebuffer();
    // SAFETY: no meter task runs on this boot. Every previous flush completed.
    unsafe {
        let frame = &mut *fb.cast::<Frame>();
        render::clear(frame);
        ui::logger::csv_notice(&mut Canvas(frame, None), title, detail);
        panel::flush(fb, panel::Orientation::Normal).await
    }
}

fn keys(pins: &[InputPin; 4]) -> u8 {
    pins.iter()
        .enumerate()
        .fold(0, |mask, (i, pin)| mask | (u8::from(pin.is_low()) << i))
}

async fn clear(pins: &[InputPin; 4]) {
    if !notice("ERASE MEDIDAS.CSV?", "Release keys, hold OK 2s").await {
        return;
    }
    // Never let the boot chord itself count as confirmation. Any other
    // button, a short hold or timeout cancels without touching flash.
    let deadline = Instant::now() + embassy_time::Duration::from_secs(20);
    let mut hold = format::Confirm::default();
    while Instant::now() < deadline {
        Timer::after_millis(10).await;
        match hold.poll(keys(pins)) {
            Some(true) => {
                let mut cleared = false;
                for i in 0..SECTORS {
                    if !format::owned(sectors()[i], i) {
                        continue;
                    }
                    if !permitted(false).await {
                        notice("CLEAR STOPPED", "Need OFF/PASS and 5 V").await;
                        return;
                    }
                    let base = START + i * flash::SECTOR;
                    let erase = core::hint::black_box(
                        flash::erase_sector as unsafe extern "C" fn(u32) -> u32,
                    );
                    // SAFETY: only exact, owned CSV headers within [START, END).
                    // No tasks, flash slices, DMA, I2C or USB active. RAM eraser.
                    let errors = cortex_m::interrupt::free(|_| unsafe { erase(base as u32) });
                    if errors != 0 || !flash::blank(base) {
                        notice("CLEAR FAILED", "Unplug meter").await;
                        return;
                    }
                    cleared = true;
                }
                notice(
                    if cleared { "CSV CLEARED" } else { "NO CSV" },
                    "Unplug meter",
                )
                .await;
                return;
            }
            Some(false) => break,
            None => (),
        }
    }
    notice("CANCELLED", "Unplug meter").await;
}

pub async fn boot(hclk: u32, pins: &[InputPin; 4], erase: bool, menu: bool, ready: bool) {
    if !permitted(menu).await {
        if ready {
            let detail = if menu {
                "Need 5 V. Unplug meter"
            } else {
                "Need OFF/PASS and 5 V"
            };
            notice("CSV BLOCKED", detail).await;
        }
        return;
    }
    if erase {
        if ready {
            clear(pins).await;
        }
        return;
    }
    // What was exported is over: the next load would add to it otherwise.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    close();
    let disk = format::Disk::new(sectors());
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    let disk = disk.with_workbook();
    if ready {
        notice(
            "USB CSV EXPORT",
            if disk.is_empty() {
                "No CSV data"
            } else if cfg!(feature = "instruments") {
                "Copy, eject, then BACK"
            } else {
                "Copy MEDIDAS.CSV to PC"
            },
        )
        .await;
    }
    if permitted(menu).await {
        #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
        let leave = || false;
        // BACK, held past its bounce.
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        let mut since = None;
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        let leave = || {
            if keys(pins) != BACK {
                since = None;
                return false;
            }
            since.get_or_insert_with(Instant::now).elapsed().as_millis() >= 50
        };
        // SAFETY: exclusive export boot, USB pins are unclaimed.
        let _left = unsafe { crate::usb_export::run(hclk, disk, leave) };
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        if _left {
            if ready {
                notice("RESTARTING", "If it stays, replug").await;
            }
            restart().await;
        }
    }
}

/// Back to measuring. A PC that has made its offer must start over too, which the
/// PD task sees to; without one, or if that fails, the meter resets alone.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
async fn restart() -> ! {
    /// The task takes a second to stop, and waits 3.5 s for the power to go and
    /// return.
    const PD_RESTART_MS: u64 = 6_000;
    let offered = crate::PD_OBSERVATION.lock(|cell| {
        let seen = cell.borrow();
        seen.pc13_high == Some(false) && seen.capabilities.is_some()
    });
    if offered {
        crate::PD_COMMANDS.send(PdCommand::Restart);
        Timer::after_millis(PD_RESTART_MS).await;
    }
    // The reset must not cut a sensor transfer short.
    let _bus = I2C3.lock().await;
    cortex_m::peripheral::SCB::sys_reset()
}
