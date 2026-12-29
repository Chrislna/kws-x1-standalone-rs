#![cfg(not(feature = "charging-logs"))]
use firmware_core::{
    buttons::{BACK, LEFT, LOG_CHORD, Navigation, OK, Page, RIGHT, SNAPSHOT_CHORD},
    charging_log::{self, SECTOR, SECTORS},
    csv_lite::{
        BLOCK_BYTES, BLOCKS, CLOSE_AT, CLOSED, Confirm, Disk, ROWS_PER_SECTOR, Recorder, Sectors,
        Status, interrupted, owned, usable,
    },
    settings::{CsvInterval, Settings},
};

use firmware_core::power_history::GraphTrace;
type Flash = [[u8; SECTOR]; SECTORS];
/// What a recording by this build holds.
const FULL: usize = ROWS_PER_SECTOR * SECTORS;
fn slices(f: &Flash) -> Sectors<'_> {
    f.each_ref().map(|s| s.as_slice())
}

fn write(f: &mut Flash, sector: usize, p: usize, words: [u32; 2]) -> bool {
    assert_eq!(p % 8, 0);
    let dst = &mut f[sector][p..p + 8];
    assert_eq!(dst, [255; 8]);
    dst[..4].copy_from_slice(&words[0].to_le_bytes());
    dst[4..].copy_from_slice(&words[1].to_le_bytes());
    true
}

fn sample(r: &mut Recorder, f: &mut Flash, ms: u64, mv: u32, ma: u32) {
    r.sample(ms, mv, ma, |i, p, w| write(f, i, p, w));
    close(r, f);
}

/// As the meter does with the first reading after a recording is over.
fn close(r: &Recorder, f: &mut Flash) {
    if cfg!(feature = "instruments")
        && matches!(r.status, Status::Saved | Status::Full)
        && let Some(i) = interrupted(slices(f))
    {
        f[i][CLOSE_AT..].copy_from_slice(&CLOSED.to_le_bytes());
    }
}

fn block(disk: &Disk<'_>, n: u32) -> [u8; BLOCK_BYTES] {
    let mut b = [0x5a; BLOCK_BYTES];
    disk.read(n, &mut b);
    b
}

// Read the exported file as a host would, following FAT12; no private
// access to Disk's row encoder or cluster calculations.
fn csv(f: &Flash) -> String {
    let d = Disk::new(slices(f));
    let boot = block(&d, 0);
    assert_eq!(&boot[510..], &[0x55, 0xaa]);
    assert_eq!(&boot[11..14], &[0, 2, 1]);
    let fat_len = u16::from_le_bytes([boot[22], boot[23]]) as u32;
    let fat: Vec<_> = (1..=fat_len)
        .flat_map(|i| {
            let b = block(&d, i);
            assert_eq!(b, block(&d, i + fat_len));
            b
        })
        .collect();
    assert_eq!(&fat[..3], &[0xf8, 255, 255]);
    let root = 1 + u32::from(boot[16]) * fat_len;
    let b = block(&d, root);
    assert_eq!(&b[32..43], b"MEDIDAS CSV");
    assert_eq!(b[43] & 1, 1);
    let length = u32::from_le_bytes(b[60..64].try_into().unwrap()) as usize;
    let mut c = u16::from_le_bytes([b[58], b[59]]) as usize;
    let mut bytes = Vec::new();
    while c < 0xff8 {
        assert!(c >= 2 && bytes.len() < length);
        bytes.extend(block(&d, root + 1 + (c - 2) as u32));
        let p = c * 3 / 2;
        c = (u16::from_le_bytes([fat[p], fat[p + 1]]) >> (4 * (c % 2))) as usize & 4095;
    }
    assert!(bytes[length..].iter().all(|&b| b == 0));
    assert_eq!(block(&d, BLOCKS - 1), [0; 512]);
    assert_eq!(block(&d, BLOCKS), [0; 512]);
    bytes.truncate(length);
    String::from_utf8(bytes).unwrap()
}

#[test]
fn excel_csv_has_real_time_and_matches_display_power() {
    let mut f = [[255; SECTOR]; SECTORS];
    let mut r = Recorder::default();
    assert!(Disk::new(slices(&f)).is_empty());
    r.toggle(555, CsvInterval::default(), slices(&f));
    sample(&mut r, &mut f, 600, 5096, 22);
    sample(&mut r, &mut f, 3554, 5002, 2);
    sample(&mut r, &mut f, 3620, 4998, 0);
    sample(&mut r, &mut f, 9750, 20000, 3250);
    r.toggle(9900, CsvInterval::default(), slices(&f));
    close(&r, &mut f);
    assert!(r.status == Status::Saved);
    sample(&mut r, &mut f, 15000, 1, 1);
    let content = csv(&f);
    assert_eq!(
        content,
        "Tiempo_s;Voltaje_V;Corriente_A;Potencia_W\r\n000000;05,096;00,022;0000,112\r\n000003;05,000;00,001;0000,005\r\n000009;20,000;03,250;0065,000\r\n"
    );
    let saved = Disk::new(slices(&f));
    assert_eq!(
        saved.curve(GraphTrace::Voltage).collect::<Vec<_>>(),
        [(0, 5096), (3, 5000), (9, 20000)]
    );
    assert_eq!(
        saved.curve(GraphTrace::Current).collect::<Vec<_>>(),
        [(0, 22), (3, 1), (9, 3250)]
    );
    assert_eq!(
        saved.curve(GraphTrace::Power).collect::<Vec<_>>(),
        [(0, 112), (3, 5), (9, 65000)]
    );
    let mut reboot = Recorder::default();
    reboot.toggle(0, CsvInterval::default(), slices(&f));
    assert!(reboot.status == Status::Saved);
    sample(&mut reboot, &mut f, 9000, 5, 5);
    assert_eq!(content, csv(&f));
}

#[test]
fn rows_average_every_reading_since_the_last_row() {
    let mut f = [[255; SECTOR]; SECTORS];
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::default(), slices(&f));
    // 0.4 s of every second at 2 A. A single reading per row would save
    // either 2 A or nothing.
    for ms in (0..=9000).step_by(100) {
        let on = ms % 1000 < 400;
        let (mv, ma) = if on { (4900, 2000) } else { (5000, 0) };
        sample(&mut r, &mut f, ms, mv, ma);
    }
    let disk = Disk::new(slices(&f));
    let current: Vec<_> = disk.curve(GraphTrace::Current).collect();
    assert_eq!(current, [(0, 2000), (3, 800), (6, 800), (9, 800)]);
    let voltage: Vec<_> = disk.curve(GraphTrace::Voltage).collect();
    assert_eq!(voltage, [(0, 4900), (3, 4960), (6, 4960), (9, 4960)]);
}

#[test]
fn an_outage_marks_the_recording_and_never_mixes_both_sides() {
    let mut f = [[255; SECTOR]; SECTORS];
    let mut r = Recorder::default();
    assert!(!r.stalled(60_000));
    r.toggle(1000, CsvInterval::default(), slices(&f));
    assert!(!r.stalled(2000));
    assert!(r.stalled(2001));
    for ms in (1000..=5000).step_by(100) {
        sample(&mut r, &mut f, ms, 9000, 3000);
        assert!(!r.stalled(ms));
    }
    assert!(r.stalled(12_000));
    // The 9 V readings taken since the last row end with the outage.
    for ms in (12_900..=13_000).step_by(100) {
        sample(&mut r, &mut f, ms, 5000, 100);
        assert!(!r.stalled(ms));
    }
    let disk = Disk::new(slices(&f));
    assert_eq!(
        disk.curve(GraphTrace::Voltage).collect::<Vec<_>>(),
        [(0, 9000), (3, 9000), (11, 5000), (12, 5000)]
    );
    r.toggle(13_100, CsvInterval::default(), slices(&f));
    assert!(r.status == Status::Saved && !r.stalled(60_000));
}

#[test]
fn fills_all_sectors_without_wrap_and_reads_straddling_rows() {
    let mut f = [[255; SECTOR]; SECTORS];
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::default(), slices(&f));
    for n in 0..=FULL as u64 {
        sample(&mut r, &mut f, n * 3000, 5000, n as u32);
    }
    assert!(r.status == Status::Full);
    let s = csv(&f);
    assert_eq!(s.lines().count(), FULL + 1);
    let disk = Disk::new(slices(&f));
    assert!(
        disk.curve(GraphTrace::Power)
            .eq((0..FULL as u32).map(|i| (i * 3, i * 5)))
    );
    for (n, row) in s.lines().skip(1).enumerate() {
        let w = n * 5;
        assert_eq!(
            row,
            format!(
                "{:06};05,000;{:02},{:03};{:04},{:03}",
                n * 3,
                n / 1000,
                n % 1000,
                w / 1000,
                w % 1000
            )
        );
    }
}

#[test]
fn every_interval_fills_its_rows_and_keeps_true_times() {
    for every in CsvInterval::ALL {
        let mut f = [[255; SECTOR]; SECTORS];
        let mut r = Recorder::default();
        r.toggle(700, every, slices(&f));
        let seconds = u64::from(every.seconds());
        for n in 0..FULL as u64 {
            assert!(r.status == Status::Recording);
            // Not due yet: joins the average only.
            sample(&mut r, &mut f, 700 + n * seconds * 1000 + 10, 5000, 100);
            sample(&mut r, &mut f, 700 + n * seconds * 1000 + 60, 5000, 100);
        }
        assert!(r.status == Status::Full && r.every == every);
        let disk = Disk::new(slices(&f));
        assert_eq!(disk.every, every);
        // At 30 s, 42 h: past the 18 h that 16 bits of seconds hold.
        assert!(
            disk.curve(GraphTrace::Current)
                .eq((0..FULL as u32).map(|n| (n * seconds as u32, 100)))
        );
        let last = format!("{:06};", (FULL as u64 - 1) * seconds);
        assert!(csv(&f).lines().last().unwrap().starts_with(&last));
    }
}

#[test]
fn a_new_interval_waits_for_the_next_recording() {
    let mut f = [[255; SECTOR]; SECTORS];
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::Seconds10, slices(&f));
    for ms in (0..=40_000).step_by(100) {
        // Too long an outage for one row, and rows late for theirs.
        if !(12_000..=33_000).contains(&ms) {
            sample(&mut r, &mut f, ms, 5000, 100);
        }
    }
    let times: Vec<_> = Disk::new(slices(&f))
        .curve(GraphTrace::Current)
        .map(|(time, _)| time)
        .collect();
    assert_eq!(times, [0, 10, 33, 40]);
    // The second press only stops, whatever the setting says by then.
    r.toggle(41_000, CsvInterval::Second1, slices(&f));
    assert!(r.status == Status::Saved && r.every == CsvInterval::Seconds10);
}

#[test]
fn a_recording_ends_before_its_times_become_ambiguous() {
    const H: u64 = 3_600_000;
    // 18 h 12 min 15 s without a reading: the saved seconds cannot tell more.
    for (gap, status) in [(65_535_000, Status::Recording), (65_536_000, Status::Full)] {
        let mut f = [[255; SECTOR]; SECTORS];
        let mut r = Recorder::default();
        r.toggle(0, CsvInterval::Seconds30, slices(&f));
        sample(&mut r, &mut f, 0, 5000, 1);
        sample(&mut r, &mut f, 30_000, 5000, 2);
        sample(&mut r, &mut f, 30_000 + gap, 5000, 3);
        assert!(r.status == status);
        let kept = Disk::new(slices(&f)).curve(GraphTrace::Current).last();
        assert_eq!(
            kept,
            Some(if status == Status::Full {
                (30, 2)
            } else {
                (65_565, 3)
            })
        );
    }
    // Outages stretch the time without filling the rows: 72 h at most.
    let mut f = [[255; SECTOR]; SECTORS];
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::Seconds30, slices(&f));
    for n in 0..=9 {
        sample(&mut r, &mut f, n * 10 * H, 5000, n as u32);
    }
    assert!(r.status == Status::Full);
    let disk = Disk::new(slices(&f));
    assert!(
        disk.curve(GraphTrace::Current)
            .eq((0..=7).map(|n| (n * 36_000, n)))
    );
}

#[test]
fn interrupted_writes_keep_prior_rows_and_do_not_create_phantom_samples() {
    for cut in 0..8 {
        let mut f = [[255; SECTOR]; SECTORS];
        let mut r = Recorder::default();
        r.toggle(0, CsvInterval::default(), slices(&f));
        sample(&mut r, &mut f, 0, 5000, 2000);
        r.sample(3000, 9000, 1500, |i, p, w| {
            write(&mut f, i, p, w);
            f[i][p + cut..p + 8].fill(255);
            false
        });
        assert!(r.status == Status::Failed);
        assert_eq!(csv(&f).lines().count(), 2);
        let disk = Disk::new(slices(&f));
        assert!(disk.curve(GraphTrace::Power).eq([(0, 10000)]));
        r.toggle(5000, CsvInterval::default(), slices(&f));
        assert!(r.status == Status::Saved);
    }
}

#[test]
fn skips_full_logger_unknown_and_torn_headers() {
    let mut f = [[255; SECTOR]; SECTORS];
    for (n, word) in charging_log::header(1, 1, false).into_iter().enumerate() {
        f[0][n * 4..n * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    f[1][200] = 0;
    f[2][..4].copy_from_slice(b"XCV1");
    let old = f;
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::default(), slices(&f));
    sample(&mut r, &mut f, 0, 80000, 17000);
    assert_eq!(&f[..3], &old[..3]);
    assert!(csv(&f).contains("80,000;17,000;1360,000"));
    assert_eq!(
        core::array::from_fn::<_, SECTORS, _>(|i| owned(&f[i], i)),
        [false, false, false, true, false]
    );
    assert!(!owned(&f[3], 4));
    let mut other = Recorder::default();
    other.toggle(0, CsvInterval::default(), slices(&[[0; SECTOR]; SECTORS]));
    assert!(other.status == Status::Occupied);
}

#[test]
fn saved_graph_survives_loss_of_recorder_and_ignores_invalid_first_row() {
    let mut f = [[255; SECTOR]; SECTORS];
    {
        let mut r = Recorder::default();
        r.toggle(0, CsvInterval::default(), slices(&f));
        sample(&mut r, &mut f, 0, 99999, 32767);
        sample(&mut r, &mut f, 65535000, 5000, 0);
    }
    let before = f;
    let disk = Disk::new(slices(&f));
    assert!(
        disk.curve(GraphTrace::Voltage)
            .eq([(0, 99999), (65535, 5000)])
    );
    assert!(
        disk.curve(GraphTrace::Power)
            .eq([(0, 99999_u32 * 32767 / 1000), (65535, 0)])
    );
    assert_eq!(f, before);
    f[0][12..16].fill(0xff);
    let broken = Disk::new(slices(&f));
    assert!(broken.is_empty());
    assert_eq!(broken.curve(GraphTrace::Power).next(), None);
}

#[test]
fn a_recording_can_use_the_blank_sectors_and_its_own() {
    let mut f = [[255; SECTOR]; SECTORS];
    assert_eq!(usable(slices(&f)), SECTORS);
    // One byte of anything else takes a sector up, wherever it is.
    f[1][SECTOR - 1] = 0;
    assert_eq!(usable(slices(&f)), SECTORS - 1);
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::Second1, slices(&f));
    sample(&mut r, &mut f, 0, 5000, 100);
    assert!(owned(&f[0], 0));
    assert_eq!(usable(slices(&f)), SECTORS - 1);
}

#[test]
fn erase_requires_release_then_two_seconds_of_ok_alone() {
    for key in [OK, SNAPSHOT_CHORD, LOG_CHORD] {
        let mut c = Confirm::default();
        for _ in 0..300 {
            assert_eq!(c.poll(key), None);
        }
    }
    for cancel in [0, BACK, RIGHT, LEFT, LOG_CHORD] {
        let mut c = Confirm::default();
        for _ in 0..10 {
            assert_eq!(c.poll(0), None);
        }
        for _ in 0..199 {
            assert_eq!(c.poll(OK), None);
        }
        let mut accept = c;
        assert_eq!(accept.poll(OK), Some(true));
        assert_eq!(c.poll(cancel), Some(false));
    }
}

#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[test]
fn erasing_takes_only_its_own_sectors_one_at_a_time_and_frees_the_recorder() {
    use firmware_core::csv_lite::{Clear, Erase, Eraser};
    let mut f = [[255; SECTOR]; SECTORS];
    // Another recorder's data in the second sector stays.
    f[1][..8].copy_from_slice(b"FOREIGN!");
    let mut eraser = Eraser::default();
    assert!(!eraser.start(0, Clear::Recording, Status::Idle, slices(&f)) && !eraser.running());
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::Second1, slices(&f));
    for second in 0..2000 {
        sample(&mut r, &mut f, second * 1000, 5000, 100);
    }
    // Never while it records.
    assert!(!eraser.start(5, Clear::Recording, r.status, slices(&f)));
    assert_eq!(eraser.step(1_000_000, slices(&f)), None);
    r.toggle(2_000_000, CsvInterval::Second1, slices(&f));
    assert!(r.status == Status::Saved);
    assert!(eraser.start(100, Clear::Recording, r.status, slices(&f)) && eraser.running());
    let mut erased = vec![];
    let mut now = 100;
    while eraser.running() {
        match eraser.step(now, slices(&f)) {
            Some(Erase::Sector(i)) => {
                f[i] = [255; SECTOR];
                erased.push((now, i));
            }
            Some(Erase::Done) => assert!(!eraser.running()),
            None => (),
        }
        now += 10;
    }
    assert_eq!(erased, [(100, 0), (200, 2)]);
    assert_eq!(f[1][..8], *b"FOREIGN!");
    assert!(csv(&f).lines().count() <= 1);
    // What said there was one before now starts.
    r.toggle(now, CsvInterval::Seconds3, slices(&f));
    assert!(r.status == Status::Recording);
}

#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[test]
fn freeing_takes_only_the_other_data_and_gives_a_recording_its_sectors_back() {
    use firmware_core::csv_lite::{Clear, Erase, Eraser};
    let run = |f: &mut Flash, status, what| {
        let mut eraser = Eraser::default();
        assert!(eraser.start(0, what, status, slices(f)));
        assert!(eraser.what() == what);
        // Nothing asked meanwhile takes its place.
        for other in [Clear::Recording, Clear::Other] {
            assert!(!eraser.start(0, other, status, slices(f)) && eraser.what() == what);
        }
        let mut erased = vec![];
        for now in (0..2_000).step_by(10) {
            if let Some(Erase::Sector(i)) = eraser.step(now, slices(f)) {
                f[i] = [255; SECTOR];
                erased.push(i);
            }
        }
        assert!(!eraser.running());
        erased
    };
    // A header left half written, in the last sector.
    let mut f = [[255; SECTOR]; SECTORS];
    f[4][..4].copy_from_slice(b"XCV1");
    assert_eq!(usable(slices(&f)), 4);
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::Second1, slices(&f));
    for second in 0..6_000 {
        // What it has taken still counts as its own.
        if second % 1_000 == 0 && r.status == Status::Recording {
            assert_eq!(usable(slices(&f)), 4);
            assert!(!Eraser::default().start(0, Clear::Other, r.status, slices(&f)));
        }
        sample(&mut r, &mut f, second * 1000, 5000, 100);
    }
    assert!(r.status == Status::Full);
    assert_eq!(
        Disk::new(slices(&f)).curve(GraphTrace::Voltage).count(),
        4 * ROWS_PER_SECTOR
    );
    let recording = f;
    assert_eq!(run(&mut f, r.status, Clear::Other), [4]);
    // Every row is still there, and there is nothing else to free.
    assert_eq!(f[..4], recording[..4]);
    assert_eq!(usable(slices(&f)), SECTORS);
    assert!(!Eraser::default().start(0, Clear::Other, r.status, slices(&f)));
    assert_eq!(run(&mut f, r.status, Clear::Recording), [0, 1, 2, 3]);
    assert_eq!(f, [[255; SECTOR]; SECTORS]);

    // An old log reserves the blank sectors of its group: they free up with the
    // one that holds the mark, and nothing is erased for them.
    f[4][SECTOR - 20..SECTOR - 12]
        .copy_from_slice(&[0x58, 0x53, 0x43, 0x31, 0x1e, 0x65, 0xa2, 0xd9]);
    assert_eq!(usable(slices(&f)), 2);
    assert_eq!(run(&mut f, Status::Idle, Clear::Other), [4]);
    assert_eq!(usable(slices(&f)), SECTORS);

    // With no room at all nothing records until it is freed.
    f.iter_mut().for_each(|sector| sector[100] = 0);
    assert_eq!(usable(slices(&f)), 0);
    let mut r = Recorder::default();
    r.toggle(0, CsvInterval::Second1, slices(&f));
    assert!(r.status == Status::Occupied);
    assert_eq!(run(&mut f, r.status, Clear::Other), [0, 1, 2, 3, 4]);
    r.toggle(0, CsvInterval::Second1, slices(&f));
    assert!(r.status == Status::Recording);
}

/// Recordings that lost their power, and the meter's next start.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
mod cuts {
    use super::*;

    /// A row every three seconds from `ms` on, with the row's number as its current.
    fn rows(r: &mut Recorder, f: &mut Flash, ms: u64, numbers: std::ops::Range<usize>) {
        for (i, n) in numbers.enumerate() {
            sample(r, f, ms + i as u64 * 3000, 5000, n as u32);
        }
    }

    fn started(f: &Flash) -> Recorder {
        let mut r = Recorder::default();
        r.toggle(0, CsvInterval::Seconds3, slices(f));
        r
    }

    fn kept(f: &Flash) -> Vec<(u32, u32)> {
        Disk::new(slices(f)).curve(GraphTrace::Current).collect()
    }

    #[test]
    fn a_recording_goes_on_after_its_last_row() {
        let mut f = [[255; SECTOR]; SECTORS];
        let mut r = started(&f);
        assert!(interrupted(slices(&f)).is_none());
        rows(&mut r, &mut f, 0, 0..4);
        // The setting may have changed: the recording keeps its pace.
        let mut r = Recorder::default();
        assert_eq!(interrupted(slices(&f)), Some(0));
        r.toggle(1500, CsvInterval::Seconds30, slices(&f));
        assert!(r.status == Status::Recording && r.every == CsvInterval::Seconds3);
        assert!(!r.stalled(2000));
        // Only whole intervals get a row, with everything read in them.
        for ms in (1500..4500).step_by(100) {
            sample(
                &mut r,
                &mut f,
                ms,
                9000,
                if ms < 3000 { 1000 } else { 2000 },
            );
        }
        assert_eq!(kept(&f).len(), 4);
        sample(&mut r, &mut f, 4500, 9000, 1500);
        rows(&mut r, &mut f, 7500, 5..7);
        assert_eq!(
            kept(&f),
            [(0, 0), (3, 1), (6, 2), (9, 3), (12, 1500), (15, 5), (18, 6)]
        );
        // Stopped by hand, it stays so.
        r.toggle(11_000, CsvInterval::Seconds3, slices(&f));
        close(&r, &mut f);
        let before = f;
        let mut r = started(&f);
        assert!(r.status == Status::Saved && interrupted(slices(&f)).is_none());
        rows(&mut r, &mut f, 0, 0..9);
        assert_eq!(f, before);
        assert_eq!(csv(&f).lines().count(), 8);
    }

    #[test]
    fn a_cut_anywhere_leaves_room_for_the_same_rows() {
        let expected: Vec<_> = (0..FULL as u32).map(|n| (n * 3, n)).collect();
        for cut in [1, 2, 1021, 1022, 1023, 2044, 4088, 4089, FULL - 1] {
            let mut f = [[255; SECTOR]; SECTORS];
            rows(&mut started(&f), &mut f, 0, 0..cut);
            let mut r = started(&f);
            assert!(r.status == Status::Recording, "{cut}");
            rows(&mut r, &mut f, 3000, cut..FULL + 1);
            assert!(r.status == Status::Full && kept(&f) == expected, "{cut}");
            assert!(started(&f).status == Status::Saved);
        }
        // Full, but the power went before that was marked.
        let mut f = [[255; SECTOR]; SECTORS];
        rows(&mut started(&f), &mut f, 0, 0..FULL);
        f[4][CLOSE_AT..].fill(255);
        assert_eq!(interrupted(slices(&f)), Some(4));
        assert!(started(&f).status == Status::Saved);
    }

    #[test]
    fn many_short_starts_add_nothing() {
        let mut f = [[255; SECTOR]; SECTORS];
        rows(&mut started(&f), &mut f, 0, 0..5);
        let before = f;
        for _ in 0..50 {
            let mut r = started(&f);
            for ms in (0..3000).step_by(100) {
                sample(&mut r, &mut f, ms, 20_000, 3000);
            }
        }
        assert_eq!(f, before);
    }

    #[test]
    fn a_torn_row_or_header_sends_it_to_the_next_sector() {
        for torn in 1..8 {
            let mut f = [[255; SECTOR]; SECTORS];
            rows(&mut started(&f), &mut f, 0, 0..5);
            // The fifth row, which has all of its bits but the last ones.
            f[0][5 * 8 + torn..6 * 8].fill(255);
            let mut r = started(&f);
            rows(&mut r, &mut f, 3000, 4..FULL);
            assert!(r.status == Status::Full);
            let kept = kept(&f);
            assert_eq!(kept.len(), 4 + 4 * ROWS_PER_SECTOR);
            assert!(
                kept.into_iter()
                    .eq((0..).map(|n| (n * 3, n)).take(4 + 4 * ROWS_PER_SECTOR))
            );
        }
        // A sector opened without time for a row, and one with half a header,
        // which is nobody's.
        for bytes in [8, 4] {
            let mut f = [[255; SECTOR]; SECTORS];
            rows(&mut started(&f), &mut f, 0, 0..ROWS_PER_SECTOR + 1);
            f[1][bytes..16].fill(255);
            if bytes == 4 {
                f[1][CLOSE_AT - 4..].fill(255);
            }
            let mut r = started(&f);
            rows(&mut r, &mut f, 3000, ROWS_PER_SECTOR..ROWS_PER_SECTOR + 9);
            assert!(owned(&f[2], 2));
            let expected = (0..ROWS_PER_SECTOR as u32 + 9).map(|n| (n * 3, n));
            assert!(kept(&f).into_iter().eq(expected));
        }
        // Without another sector it is over.
        let mut f = [[0; SECTOR]; SECTORS];
        f[4].fill(255);
        rows(&mut started(&f), &mut f, 0, 0..5);
        f[4][5 * 8 + 3..6 * 8].fill(255);
        let before = f;
        let mut r = started(&f);
        assert!(r.status == Status::Saved);
        rows(&mut r, &mut f, 3000, 4..9);
        // Marked now, and nothing else.
        assert_eq!(f[4][..CLOSE_AT], before[4][..CLOSE_AT]);
        assert!(interrupted(slices(&f)).is_none() && kept(&f).len() == 4);
    }

    #[test]
    fn it_never_goes_back_to_a_sector_before_its_last() {
        let mut f = [[255; SECTOR]; SECTORS];
        f[0][100] = 0;
        rows(&mut started(&f), &mut f, 0, 0..5);
        assert!(owned(&f[1], 1));
        // Freed while the recording waited.
        f[0].fill(255);
        let mut r = started(&f);
        rows(&mut r, &mut f, 3000, 5..FULL);
        assert!(r.status == Status::Full && f[0] == [255; SECTOR]);
        let expected = (0..4 * ROWS_PER_SECTOR as u32).map(|n| (n * 3, n));
        assert!(kept(&f).into_iter().eq(expected));
    }

    #[test]
    fn recordings_of_other_builds_are_never_resumed() {
        let mut f = [[255; SECTOR]; SECTORS];
        rows(&mut started(&f), &mut f, 0, 0..5);
        // They write no mark.
        f[0][CLOSE_AT - 4..].fill(255);
        let before = f;
        let mut r = started(&f);
        assert!(r.status == Status::Saved && interrupted(slices(&f)).is_none());
        rows(&mut r, &mut f, 3000, 5..9);
        assert_eq!(f, before);
    }

    #[test]
    fn it_goes_on_past_the_eighteen_hours_of_the_saved_seconds() {
        let mut f = [[255; SECTOR]; SECTORS];
        let mut r = Recorder::default();
        r.toggle(0, CsvInterval::Seconds30, slices(&f));
        for n in 0..3000 {
            sample(&mut r, &mut f, n * 30_000, 5000, n as u32);
        }
        let mut r = started(&f);
        assert!(r.every == CsvInterval::Seconds30);
        for n in 1..=1500 {
            sample(&mut r, &mut f, n * 30_000, 5000, 2999 + n as u32);
        }
        assert!(kept(&f).into_iter().eq((0..4500).map(|n| (n * 30, n))));
    }
}

#[test]
fn toggle_fires_once_only_after_half_a_second_without_changing_settings() {
    let mut nav = Navigation::<false>::for_build(Page::default(), Settings::default());
    for n in 1..=200 {
        let (input, command) = nav.update(LOG_CHORD);
        assert_eq!(input.csv_toggle, u8::from(n >= 50));
        assert_eq!(input.settings, Settings::default());
        assert!(command.is_none());
    }
    for _ in 0..80 {
        assert_eq!(nav.update(LEFT).0.csv_toggle, 1);
    }
    nav.update(0);
    for _ in 0..50 {
        nav.update(LOG_CHORD);
    }
    assert_eq!(nav.update(0).0.csv_toggle, 2);
}
