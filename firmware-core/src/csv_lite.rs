//! One session, started by hand or, if the settings say so, by a load. Never
//! erase on start, stop, export or power loss. INSTRUMENTS goes on with one that lost
//! its power ([`interrupted`]).
//! Each slot ends with a separate commit word. Time is elapsed, not wall time.
use crate::charging_log::{SECTOR, SECTORS, sector_free};
use crate::settings::CsvInterval;

pub type Sectors<'a> = [&'a [u8]; SECTORS];
/// Require a stable release before a fresh 2 s OK hold, polled every 10 ms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Confirm {
    ticks: u16,
}

impl Confirm {
    /// How far the hold is, in twelfths.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    pub fn swept(self) -> u8 {
        const _: () = assert!(crate::buttons::RESET_STEPS == 12);
        (self.ticks.saturating_sub(10) * 12 / 200) as u8
    }

    pub fn poll(&mut self, mask: u8) -> Option<bool> {
        if self.ticks < 10 {
            self.ticks = if mask == 0 { self.ticks + 1 } else { 0 };
        } else if mask == crate::buttons::OK {
            self.ticks += 1;
            if self.ticks == 210 {
                return Some(true);
            }
        } else if self.ticks > 10 || mask != 0 {
            return Some(false);
        }
        None
    }
}
/// A longer pause between readings starts the average over, so a row never
/// mixes readings from both sides of an outage.
const MAX_GAP: u64 = 500;
/// Without a reading for this long, a running recording is not saving.
const STALLED: u64 = 1000;
const STRIDE: usize = 8;
const ROWS: usize = SECTOR / STRIDE - 1;
/// This build goes on with a recording that a power cut interrupted.
const RESUMES: bool = cfg!(all(feature = "instruments", not(feature = "charging-logs")));
/// Rows this build saves in each sector a recording can use ([`usable`]). One that
/// resumes keeps the last slot for [`OPEN`].
pub const ROWS_PER_SECTOR: usize = ROWS - RESUMES as usize;
/// The most rows in a recording, by any build, with every sector free.
pub const CAPACITY: usize = ROWS * SECTORS;
/// A row keeps the low 16 bits of its elapsed seconds. They restart after
/// 18 h, which a reader sees as a time before the previous row's: at most
/// this often in one recording, and never by 18 h or more between two rows.
const RESTARTS: usize = 3;
const TIME_LIMIT: u32 = (RESTARTS as u32 + 1) << 16;
const MAGIC: u32 = u32::from_le_bytes(*b"XCV1");
/// Where a sector says whether its recording was stopped: [`OPEN`] from the start,
/// and [`CLOSED`] in the word after it once stopped. No row reads like either, so
/// other builds end the sector there. Theirs have no mark, and are never resumed.
const MARK: usize = ROWS * STRIDE;
const OPEN: u32 = u32::from_le_bytes(*b"OPEN");
/// Where [`CLOSED`] goes in the sector that [`interrupted`] names.
pub const CLOSE_AT: usize = MARK + 4;
pub const CLOSED: u32 = !OPEN;
/// An erased word.
pub const BLANK: u32 = !0;
const fn header(index: usize) -> [u32; 2] {
    [MAGIC, !MAGIC ^ index as u32]
}

fn pair(bytes: &[u8]) -> [u32; 2] {
    core::array::from_fn(|i| {
        let p = i * 4;
        u32::from_le_bytes([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]])
    })
}

pub fn owned(bytes: &[u8], index: usize) -> bool {
    index < SECTORS && bytes.len() == SECTOR && pair(bytes) == header(index)
}

/// Sectors a recording can fill: blank ones and its own. Whatever else is there
/// stays, until [`Eraser`] is asked to clear it.
pub fn usable(sectors: Sectors<'_>) -> usize {
    (0..SECTORS)
        .filter(|&i| owned(sectors[i], i) || sector_free(sectors, i))
        .count()
}

/// The last sector of a recording that nobody stopped: its power went, or it still
/// runs.
pub fn interrupted(sectors: Sectors<'_>) -> Option<usize> {
    let last = (0..SECTORS).rev().find(|&i| owned(sectors[i], i))?;
    (pair(&sectors[last][MARK..]) == [OPEN, BLANK]).then_some(last)
}

// CRC-16/CCITT with the top bit discarded. A committed word always has
// bit 31 clear, so a blank second word never validates a torn sample.
fn seal(value: u32, seconds: u16) -> u32 {
    let mut crc = 0xffffu16;
    for byte in value.to_le_bytes().into_iter().chain(seconds.to_le_bytes()) {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & 0x8000 != 0 { 0x1021 } else { 0 };
        }
    }
    u32::from(seconds) | (u32::from(crc & 0x7fff) << 16)
}

fn valid([value, word]: [u32; 2]) -> bool {
    word == seal(value, word as u16)
}

#[derive(Default)]
pub struct Recorder {
    /// The pace this recording started with.
    pub every: CsvInterval,
    free: u8,
    sector: usize,
    row: usize,
    start: u64,
    next: u64,
    /// Elapsed seconds of the last row.
    saved: u32,
    /// Readings since the last row, in mV and mA, and when the last one came.
    sums: [u32; 2],
    count: u32,
    last: u64,
    pub status: Status,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Idle,
    Recording,
    Saved,
    Full,
    Occupied,
    Failed,
}

impl Recorder {
    /// This new recording, but after the last row of an interrupted one and at its
    /// pace. How long the power was gone is not known, so its time goes on from that
    /// row too, and the next one comes after a whole interval.
    #[inline(never)]
    fn resume(mut self, sectors: Sectors<'_>) -> Option<Self> {
        self.sector = interrupted(sectors)?;
        let disk = Disk::new(sectors);
        (self.saved, ..) = disk.reading(disk.len().checked_sub(1)?)?;
        if disk.len() > 1 {
            self.every = disk.every;
        }
        self.start = self.last.wrapping_sub(u64::from(self.saved) * 1000);
        self.next += u64::from(self.every.seconds()) * 1000;
        // Nothing can follow a row that the cut left half written, nor a header
        // without rows: the next sector can. They are read in order.
        self.free &= u8::MAX << (self.sector + 1);
        self.row = disk.rows[self.sector];
        if self.row == 0 || pair(&sectors[self.sector][(self.row + 1) * STRIDE..]) != [BLANK; 2] {
            self.row = ROWS_PER_SECTOR;
            if self.free == 0 {
                return None;
            }
        }
        self.status = Status::Recording;
        Some(self)
    }

    /// Stop, or start with a row `every` so often, or go on with a recording that
    /// was interrupted before this start of the meter.
    pub fn toggle(&mut self, now: u64, every: CsvInterval, sectors: Sectors<'_>) {
        if self.status == Status::Recording {
            self.status = if self.row == 0 {
                Status::Idle
            } else {
                Status::Saved
            };
            return;
        }
        let free = (0..SECTORS)
            .filter(|&i| sector_free(sectors, i))
            .fold(0u8, |free, i| free | 1 << i);
        let new = Self {
            every,
            free,
            sector: free.trailing_zeros() as usize,
            start: now,
            next: now,
            last: now,
            status: if free == 0 {
                Status::Occupied
            } else {
                Status::Recording
            },
            ..Self::default()
        };
        let next = if (0..SECTORS).all(|i| !owned(sectors[i], i)) {
            Some(new)
        } else if RESUMES && self.status == Status::Idle {
            new.resume(sectors)
        } else {
            None
        };
        match next {
            Some(next) => *self = next,
            None => self.status = Status::Saved,
        }
    }

    pub fn due(&self, ms: u64) -> bool {
        self.status == Status::Recording && ms >= self.next
    }

    /// Recording, but the readings stopped: nothing is being saved.
    pub fn stalled(&self, ms: u64) -> bool {
        self.status == Status::Recording && ms.saturating_sub(self.last) > STALLED
    }

    /// Take every calibrated reading and save their average once per interval;
    /// the first row is the first reading alone. Missed intervals are visible
    /// in elapsed times. Never invent zero-current samples or catch up by
    /// repeating an observation.
    pub fn sample(
        &mut self,
        ms: u64,
        mv: u32,
        ma: u32,
        mut program: impl FnMut(usize, usize, [u32; 2]) -> bool,
    ) {
        if self.status != Status::Recording {
            return;
        }
        if ms.saturating_sub(self.last) > MAX_GAP {
            self.sums = [0; 2];
            self.count = 0;
        }
        self.last = ms;
        self.sums[0] += mv;
        self.sums[1] += ma;
        self.count += 1;
        if !self.due(ms) {
            return;
        }
        let [mv, ma] = self.sums.map(|sum| (sum + self.count / 2) / self.count);
        // A resumed recording started before the meter did.
        let elapsed = ms.wrapping_sub(self.start);
        let seconds = u32::try_from(elapsed / 1000).unwrap_or(u32::MAX);
        if seconds >= TIME_LIMIT || seconds - self.saved > u32::from(u16::MAX) {
            self.status = Status::Full;
            return;
        }
        if mv >= 100_000 || ma >= 1 << 15 {
            self.status = Status::Failed;
            return;
        }
        if self.row == ROWS_PER_SECTOR {
            self.sector = self.free.trailing_zeros() as usize;
            self.row = 0;
        }
        let i = self.sector;
        if self.row == 0 {
            if i >= SECTORS
                || !program(i, 0, header(i))
                || RESUMES && !program(i, MARK, [OPEN, BLANK])
            {
                self.status = Status::Failed;
                return;
            }
            self.free &= !(1 << i);
        }
        // 17 bits for calibrated millivolts, 15 for absolute milliamps.
        let value = mv | (ma << 17);
        let words = [value, seal(value, seconds as u16)];
        if !program(i, (self.row + 1) * STRIDE, words) {
            self.status = Status::Failed;
            return;
        }
        self.row += 1;
        self.sums = [0; 2];
        self.count = 0;
        self.saved = seconds;
        let period = u64::from(self.every.seconds()) * 1000;
        self.next = ms + period - elapsed % period;
        if self.row == ROWS_PER_SECTOR && self.free == 0 {
            self.status = Status::Full;
        }
    }
}

/// What an [`Eraser`] clears. Neither ever touches the other's sectors.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Clear {
    #[default]
    Recording,
    /// Data this recorder did not write: another firmware's, or a header that
    /// a power cut left half written.
    Other,
}

#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
impl Clear {
    /// The first sector to erase. One that is blank but reserved by an old log
    /// is not erased: it frees up with the sector that reserves it.
    pub fn first(self, sectors: Sectors<'_>) -> Option<usize> {
        match self {
            Self::Recording => saved(sectors),
            Self::Other => (0..SECTORS)
                .find(|&i| !owned(sectors[i], i) && !crate::charging_log::erased(sectors[i])),
        }
    }
}

/// What to do next to erase a saved recording.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erase {
    Sector(usize),
    Done,
}

/// Erases a saved recording, or what keeps a recording out of the other sectors,
/// a sector at a time: readings, keys and a PD session go on in between.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
#[derive(Default)]
pub struct Eraser {
    /// When the next sector is due.
    due: Option<u64>,
    /// What it clears.
    what: Clear,
}

#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
impl Eraser {
    /// Between two sectors, each of which stops everything for up to 20 ms.
    pub const PAUSE_MS: u64 = 100;

    /// Take a confirmed request: true if there is something to erase. Never while
    /// a recording or another erase runs.
    pub fn start(&mut self, now: u64, what: Clear, status: Status, sectors: Sectors<'_>) -> bool {
        if self.running() || status == Status::Recording || what.first(sectors).is_none() {
            return false;
        }
        self.due = Some(now);
        self.what = what;
        true
    }

    pub fn running(&self) -> bool {
        self.due.is_some()
    }

    /// What was last asked for.
    pub fn what(&self) -> Clear {
        self.what
    }

    /// The next step once it is due. Only what was asked for is ever named: the
    /// sectors with this recorder's header, or those with other data.
    pub fn step(&mut self, now: u64, sectors: Sectors<'_>) -> Option<Erase> {
        if self.due.is_none_or(|due| now < due) {
            return None;
        }
        let next = self.what.first(sectors);
        self.due = next.map(|_| now + Self::PAUSE_MS);
        Some(next.map_or(Erase::Done, Erase::Sector))
    }
}

/// The first sector of a saved recording, if there is one.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
pub fn saved(sectors: Sectors<'_>) -> Option<usize> {
    (0..SECTORS).find(|&i| owned(sectors[i], i))
}

/// This build also exports the recording as a workbook ([`crate::xlsx`]).
const WORKBOOK: bool = cfg!(all(feature = "instruments", not(feature = "charging-logs")));
// Read-only FAT12 superfloppy, contiguous read-only files. No raw flash
// or stale bytes in slack. Fixed-width rows allow random sector reads.
pub const BLOCK_BYTES: usize = 512;
pub const BLOCKS: u32 = if WORKBOOK { 2048 } else { 1024 };
const FAT: usize = if WORKBOOK { 6 } else { 3 };
const ROOT: usize = 1 + 2 * FAT;
const DATA: usize = ROOT + 1;
const LABEL: &[u8; 11] = b"KWS CSV    ";
const COLUMNS: &[u8] = b"Tiempo_s;Voltaje_V;Corriente_A;Potencia_W\r\n";
const TEMPLATE: &[u8; 31] = b"000000;00,000;00,000;0000,000\r\n";
const _: () =
    assert!(COLUMNS.len() + CAPACITY * TEMPLATE.len() <= (BLOCKS as usize - DATA) * BLOCK_BYTES);

#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
const _: () = assert!(
    (COLUMNS.len() + CAPACITY * TEMPLATE.len()).div_ceil(BLOCK_BYTES)
        + crate::xlsx::most(CAPACITY).div_ceil(BLOCK_BYTES)
        <= BLOCKS as usize - DATA
);
/// MEDIDAS.xlsx in the root directory: a long name, which its extension needs,
/// and the short one after it, whose checksum ties them together.
#[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
const WORKBOOK_NAMES: [u8; 64] = {
    let long = b"MEDIDAS.xlsx\0";
    let short = b"MEDIDA~1XLS";
    let mut entry = [0; 64];
    // The first and last piece of the name, marked as one.
    entry[0] = 0x41;
    entry[11] = 0x0f;
    let mut i = 0;
    while i < long.len() {
        // Characters 1 to 5, 6 to 11 and 12 to 13, of two bytes each.
        entry[2 * i
            + if i < 5 {
                1
            } else if i < 11 {
                4
            } else {
                6
            }] = long[i];
        i += 1;
    }
    let mut sum = 0u8;
    i = 0;
    while i < short.len() {
        sum = sum.rotate_right(1).wrapping_add(short[i]);
        entry[32 + i] = short[i];
        i += 1;
    }
    entry[13] = sum;
    // Read-only, dated 1 January 1980.
    entry[32 + 11] = 0x21;
    entry[32 + 24] = 0x21;
    entry
};

/// Write `number` over a field's digits, keeping its decimal mark.
pub(crate) fn digits(field: &mut [u8], mut number: u32) {
    for d in field.iter_mut().rev() {
        if d.is_ascii_digit() {
            *d = b'0' + (number % 10) as u8;
            number /= 10;
        }
    }
}

pub struct Disk<'a> {
    sectors: Sectors<'a>,
    rows: [usize; SECTORS],
    /// The rows where the saved seconds start over.
    restarts: [usize; RESTARTS],
    /// The pace of the recording, as most rows show it: it is not saved.
    pub every: CsvInterval,
    size: usize,
    /// The workbook, if it was asked for and there is something to put in it.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    book: Option<crate::xlsx::Book>,
}

impl<'a> Disk<'a> {
    pub fn new(sectors: Sectors<'a>) -> Self {
        let mut restarts = [usize::MAX; RESTARTS];
        let mut free = restarts.iter_mut();
        let mut paces = CsvInterval::ALL.map(|every| (0u16, every));
        let mut previous: Option<u16> = None;
        let mut total = 0;
        let rows = core::array::from_fn(|i| {
            let bytes = sectors[i];
            if !owned(bytes, i) {
                return 0;
            }
            let first = total;
            for slot in bytes[STRIDE..].as_chunks::<STRIDE>().0 {
                let words = pair(slot);
                if !valid(words) {
                    break;
                }
                let time = words[1] as u16;
                if let Some(last) = previous.replace(time) {
                    if time < last
                        && let Some(row) = free.next()
                    {
                        *row = total;
                    }
                    let step = time.wrapping_sub(last);
                    if let Some(pace) = paces.iter_mut().find(|(_, e)| e.seconds() == step) {
                        pace.0 += 1;
                    }
                }
                total += 1;
            }
            total - first
        });
        let most = paces.into_iter().max_by_key(|(count, _)| *count);
        Self {
            sectors,
            rows,
            restarts,
            every: most
                .filter(|(count, _)| *count != 0)
                .map_or_else(CsvInterval::default, |(_, every)| every),
            size: COLUMNS.len() + rows.iter().sum::<usize>() * TEMPLATE.len(),
            #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
            book: None,
        }
    }

    /// Offer the recording as a workbook too, which goes through it once more.
    #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
    pub fn with_workbook(mut self) -> Self {
        self.book = crate::xlsx::Book::new(&self);
        self
    }

    fn workbook_size(&self) -> usize {
        #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
        return self.book.as_ref().map_or(0, |book| book.size());
        #[cfg(not(all(feature = "instruments", not(feature = "charging-logs"))))]
        0
    }

    /// Saved rows.
    pub fn len(&self) -> usize {
        self.rows.iter().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Iterate only the committed prefixes already validated for USB export.
    /// Keep millivolts in u32: the CSV format allows up to 99,999 mV.
    pub fn curve(
        &self,
        trace: crate::power_history::GraphTrace,
    ) -> impl Iterator<Item = (u32, u32)> + '_ {
        use crate::power_history::GraphTrace;
        (0..self.len()).filter_map(move |n| {
            let (time, mv, ma) = self.reading(n)?;
            let value = match trace {
                GraphTrace::Power => mv * ma / 1000,
                GraphTrace::Voltage => mv,
                GraphTrace::Current => ma,
            };
            Some((time, value))
        })
    }

    /// Row `n`: elapsed seconds, millivolts and milliamps.
    pub(crate) fn reading(&self, mut n: usize) -> Option<(u32, u32, u32)> {
        let restarts = self.restarts.iter().filter(|row| **row <= n).count() as u32;
        for (i, count) in self.rows.iter().copied().enumerate() {
            if n >= count {
                n -= count;
                continue;
            }
            let [value, time] = pair(&self.sectors[i][(n + 1) * STRIDE..]);
            let time = restarts << 16 | time & 0xffff;
            return Some((time, value & 0x1ffff, value >> 17));
        }
        None
    }

    fn row(&self, n: usize) -> [u8; TEMPLATE.len()] {
        if let Some((time, mv, ma)) = self.reading(n) {
            let mut row = *TEMPLATE;
            for (p, number) in [(0, time), (7, mv), (14, ma), (21, mv * ma / 1000)] {
                let end = match p {
                    21 => 29,
                    _ => p + 6,
                };
                digits(&mut row[p..end], number);
            }
            return row;
        }
        [0; TEMPLATE.len()]
    }

    pub fn read(&self, lba: u32, b: &mut [u8; BLOCK_BYTES]) {
        b.fill(0);
        let sector = lba as usize;
        // The clusters, of one sector each, count from 2: the CSV's and then the
        // workbook's.
        let csv = self.size.div_ceil(BLOCK_BYTES);
        let last = 1 + csv + self.workbook_size().div_ceil(BLOCK_BYTES);
        if sector == 0 {
            b[..11].copy_from_slice(b"\xeb\x3c\x90MSDOS5.0");
            for (offset, number) in [
                (11, BLOCK_BYTES as u16),
                (14, 1),
                (17, 16),
                (19, BLOCKS as u16),
                (22, FAT as u16),
                (24, 1),
                (26, 1),
            ] {
                b[offset..offset + 2].copy_from_slice(&number.to_le_bytes());
            }
            b[13] = 1;
            b[16] = 2;
            b[21] = 0xf8;
            b[38] = 0x29;
            b[39..43].copy_from_slice(&MAGIC.to_le_bytes());
            b[43..54].copy_from_slice(LABEL);
            b[54..62].copy_from_slice(b"FAT12   ");
            b[510..].copy_from_slice(&[0x55, 0xaa]);
        } else if sector < ROOT {
            let start = (sector - 1) % FAT * BLOCK_BYTES;
            for cluster in 0..=last {
                let value: u16 = if cluster == 0 {
                    0xff8
                } else if cluster == 1 || cluster == 1 + csv || cluster == last {
                    0xfff
                } else {
                    (cluster + 1) as u16
                };
                let at = cluster + cluster / 2;
                for (j, byte) in (value << (4 * (cluster % 2)))
                    .to_le_bytes()
                    .into_iter()
                    .enumerate()
                {
                    if let Some(dest) = b.get_mut((at + j).wrapping_sub(start)) {
                        *dest |= byte;
                    }
                }
            }
        } else if sector == ROOT {
            b[..11].copy_from_slice(LABEL);
            b[11] = 8;
            b[32..43].copy_from_slice(b"MEDIDAS CSV");
            b[43] = 0x21;
            b[56] = 0x21;
            b[58] = 2;
            b[60..64].copy_from_slice(&(self.size as u32).to_le_bytes());
            #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
            if let Some(book) = &self.book {
                b[64..128].copy_from_slice(&WORKBOOK_NAMES);
                b[122..124].copy_from_slice(&(2 + csv as u16).to_le_bytes());
                b[124..128].copy_from_slice(&(book.size() as u32).to_le_bytes());
            }
        } else if lba < BLOCKS && sector - DATA >= csv {
            #[cfg(all(feature = "instruments", not(feature = "charging-logs")))]
            if let Some(book) = &self.book {
                book.read(self, (sector - DATA - csv) * BLOCK_BYTES, b);
            }
        } else if lba < BLOCKS {
            let start = (sector - DATA) * BLOCK_BYTES;
            let end = (start + BLOCK_BYTES).min(self.size);
            let mut at = start;
            while at < end {
                let row;
                let src = if at < COLUMNS.len() {
                    &COLUMNS[at..]
                } else {
                    let pos = at - COLUMNS.len();
                    row = self.row(pos / TEMPLATE.len());
                    &row[pos % TEMPLATE.len()..]
                };
                let count = src.len().min(end - at);
                b[at - start..at - start + count].copy_from_slice(&src[..count]);
                at += count;
            }
        }
    }
}
