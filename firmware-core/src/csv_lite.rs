//! One manually armed session. Never erase on start, stop, export or power loss.
//! Each slot ends with a separate commit word. Time is elapsed, not wall time.
use crate::charging_log::{SECTOR, SECTORS, sector_free};
use crate::settings::CsvInterval;

pub type Sectors<'a> = [&'a [u8]; SECTORS];
/// Clear boot only. Require a stable release before a fresh 2 s OK hold.
#[derive(Default, Clone, Copy)]
pub struct Confirm {
    ticks: u16,
}

impl Confirm {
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
/// Rows in a recording with every sector free.
pub const CAPACITY: usize = ROWS * SECTORS;
/// A row keeps the low 16 bits of its elapsed seconds. They restart after
/// 18 h, which a reader sees as a time before the previous row's: at most
/// this often in one recording, and never by 18 h or more between two rows.
const RESTARTS: usize = 3;
const TIME_LIMIT: u32 = (RESTARTS as u32 + 1) << 16;
const MAGIC: u32 = u32::from_le_bytes(*b"XCV1");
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
    /// Stop, or start with a row `every` so often.
    pub fn toggle(&mut self, now: u64, every: CsvInterval, sectors: Sectors<'_>) {
        if self.status == Status::Recording {
            self.status = if self.row == 0 {
                Status::Idle
            } else {
                Status::Saved
            };
            return;
        }
        let mut free = 0u8;
        for (i, sector) in sectors.iter().enumerate() {
            if owned(sector, i) {
                self.status = Status::Saved;
                return;
            }
            if sector_free(sectors, i) {
                free |= 1 << i;
            }
        }
        *self = Self {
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
        let elapsed = ms - self.start;
        let seconds = u32::try_from(elapsed / 1000).unwrap_or(u32::MAX);
        if seconds >= TIME_LIMIT || seconds - self.saved > u32::from(u16::MAX) {
            self.status = Status::Full;
            return;
        }
        if mv >= 100_000 || ma >= 1 << 15 {
            self.status = Status::Failed;
            return;
        }
        if self.row == ROWS {
            self.sector = self.free.trailing_zeros() as usize;
            self.row = 0;
        }
        let i = self.sector;
        if self.row == 0 {
            if i >= SECTORS || !program(i, 0, header(i)) {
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
        self.next = self.start + (elapsed / period + 1) * period;
        if self.row == ROWS && self.free == 0 {
            self.status = Status::Full;
        }
    }
}

// Read-only FAT12 superfloppy, one contiguous read-only file. No raw flash
// or stale bytes in slack. Fixed-width rows allow random sector reads.
pub const BLOCK_BYTES: usize = 512;
pub const BLOCKS: u32 = 1024;
const FAT: usize = 3;
const ROOT: usize = 1 + 2 * FAT;
const DATA: usize = ROOT + 1;
const LABEL: &[u8; 11] = b"KWS CSV    ";
const COLUMNS: &[u8] = b"Tiempo_s;Voltaje_V;Corriente_A;Potencia_W\r\n";
const TEMPLATE: &[u8; 31] = b"000000;00,000;00,000;0000,000\r\n";
const _: () =
    assert!(COLUMNS.len() + CAPACITY * TEMPLATE.len() <= (BLOCKS as usize - DATA) * BLOCK_BYTES);

pub struct Disk<'a> {
    sectors: Sectors<'a>,
    rows: [usize; SECTORS],
    /// The rows where the saved seconds start over.
    restarts: [usize; RESTARTS],
    /// The pace of the recording, as most rows show it: it is not saved.
    pub every: CsvInterval,
    size: usize,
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
        }
    }

    pub fn empty(&self) -> bool {
        self.size == COLUMNS.len()
    }

    /// Iterate only the committed prefixes already validated for USB export.
    /// Keep millivolts in u32: the CSV format allows up to 99,999 mV.
    pub fn curve(
        &self,
        trace: crate::power_history::GraphTrace,
    ) -> impl Iterator<Item = (u32, u32)> + '_ {
        use crate::power_history::GraphTrace;
        (0..self.rows.iter().sum::<usize>()).filter_map(move |n| {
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
    fn reading(&self, mut n: usize) -> Option<(u32, u32, u32)> {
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
            for (p, mut number) in [(0, time), (7, mv), (14, ma), (21, mv * ma / 1000)] {
                let end = match p {
                    21 => 29,
                    _ => p + 6,
                };
                for d in row[p..end].iter_mut().rev() {
                    if *d != b',' {
                        *d = b'0' + (number % 10) as u8;
                        number /= 10;
                    }
                }
            }
            return row;
        }
        [0; TEMPLATE.len()]
    }

    pub fn read(&self, lba: u32, b: &mut [u8; BLOCK_BYTES]) {
        b.fill(0);
        let sector = lba as usize;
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
            let last = 1 + self.size.div_ceil(BLOCK_BYTES);
            for cluster in 0..=last {
                let value: u16 = if cluster == 0 {
                    0xff8
                } else if cluster == 1 || cluster == last {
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
