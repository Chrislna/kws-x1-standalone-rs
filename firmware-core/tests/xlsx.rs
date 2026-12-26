//! Reads the export drive as a PC does: FAT12 with a long name, then the ZIP
//! through its directory, then the cells. The workbooks stay in Cargo's folder
//! for tests, to open them in Excel by hand.
#![cfg(all(feature = "instruments", not(feature = "charging-logs")))]
use firmware_core::{
    charging_log::{SECTOR, SECTORS},
    csv_lite::{BLOCK_BYTES, BLOCKS, CAPACITY, Disk, Recorder, Sectors},
    settings::CsvInterval,
    xlsx::{Book, most},
};

type Flash = [[u8; SECTOR]; SECTORS];

fn slices(flash: &Flash) -> Sectors<'_> {
    flash.each_ref().map(|sector| sector.as_slice())
}

/// Record a reading every `step` ms until `rows` rows are saved.
fn record(rows: usize, every: CsvInterval, reading: impl Fn(u64) -> (u32, u32)) -> Flash {
    let mut flash = [[255; SECTOR]; SECTORS];
    let mut recorder = Recorder::default();
    recorder.toggle(0, every, slices(&flash));
    for row in 0..rows as u64 {
        let ms = row * u64::from(every.seconds()) * 1000;
        let (mv, ma) = reading(ms / 1000);
        recorder.sample(ms, mv, ma, |sector, at, words| {
            let slot = &mut flash[sector][at..at + 8];
            slot[..4].copy_from_slice(&words[0].to_le_bytes());
            slot[4..].copy_from_slice(&words[1].to_le_bytes());
            true
        });
    }
    flash
}

/// A phone: a steady charge that tapers off.
fn charge(second: u64) -> (u32, u32) {
    let ma = if second < 6000 {
        2900 + (second % 90) as u32
    } else {
        2900 * 1500 / (1500 + (second - 6000) as u32)
    };
    (9100 - ma / 20, ma)
}

fn word(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
}

fn long(bytes: &[u8], at: usize) -> usize {
    word(bytes, at) | word(bytes, at + 2) << 16
}

fn block(disk: &Disk<'_>, lba: usize) -> [u8; BLOCK_BYTES] {
    let mut data = [0x5a; BLOCK_BYTES];
    disk.read(lba as u32, &mut data);
    data
}

/// Every file on the drive, by the name Windows shows.
fn files(disk: &Disk<'_>) -> Vec<(String, Vec<u8>)> {
    let boot = block(disk, 0);
    let (reserved, length) = (word(&boot, 14), word(&boot, 22));
    assert_eq!(word(&boot, 19), BLOCKS as usize);
    let fat: Vec<u8> = (0..length)
        .flat_map(|i| {
            let copy = block(disk, reserved + i);
            assert_eq!(copy, block(disk, reserved + length + i));
            copy
        })
        .collect();
    let next = |cluster: usize| word(&fat, cluster * 3 / 2) >> (4 * (cluster % 2)) & 0xfff;
    let root = reserved + usize::from(boot[16]) * length;
    let data = root + word(&boot, 17) * 32 / BLOCK_BYTES;
    // The table covers every cluster, and FAT12 has fewer than 4085.
    let clusters = BLOCKS as usize - data;
    assert!(clusters < 4085 && (clusters + 2) * 3 / 2 <= fat.len());

    let mut used = vec![false; clusters + 2];
    let mut found = Vec::new();
    let mut name: Option<(String, u8)> = None;
    let entries = block(disk, root);
    for entry in entries.as_chunks::<32>().0 {
        if entry[0] == 0 {
            break;
        }
        if entry[11] == 0x0f {
            // One piece holds the whole name.
            assert_eq!((entry[0], entry[12], word(entry, 26)), (0x41, 0, 0));
            let units: Vec<u16> = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
                .map(|at| word(entry, at) as u16)
                .into_iter()
                .take_while(|unit| *unit != 0)
                .collect();
            name = Some((String::from_utf16(&units).unwrap(), entry[13]));
            continue;
        }
        if entry[11] & 8 != 0 {
            continue;
        }
        assert_eq!(entry[11] & 1, 1, "read-only");
        let short = &entry[..11];
        let sum = short
            .iter()
            .fold(0u8, |sum, byte| sum.rotate_right(1).wrapping_add(*byte));
        let name = match name.take() {
            Some((name, of)) => {
                assert_eq!(of, sum);
                name
            }
            None => {
                let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
                format!("{}.{}", text(&short[..8]).trim(), text(&short[8..]))
            }
        };
        let size = long(entry, 28);
        let mut bytes = Vec::new();
        let mut cluster = word(entry, 26);
        while cluster < 0xff8 {
            assert!(cluster >= 2 && !core::mem::replace(&mut used[cluster], true));
            bytes.extend(block(disk, data + cluster - 2));
            cluster = next(cluster);
        }
        assert_eq!(bytes.len(), size.next_multiple_of(BLOCK_BYTES));
        assert!(
            bytes[size..].iter().all(|byte| *byte == 0),
            "no stale bytes"
        );
        bytes.truncate(size);
        found.push((name, bytes));
    }
    for (cluster, used) in used.iter().enumerate().skip(2) {
        assert_eq!(*used, next(cluster) != 0, "cluster {cluster}");
    }
    found
}

/// The parts of a stored ZIP, found from its end and checked against each header.
fn unzip(zip: &[u8]) -> Vec<(String, String)> {
    let end = zip.len() - 22;
    assert_eq!(&zip[end..end + 4], b"PK\x05\x06");
    let count = word(zip, end + 10);
    assert_eq!(word(zip, end + 8), count);
    let mut at = long(zip, end + 16);
    assert_eq!(at + long(zip, end + 12), end);
    let mut expected = 0;
    let parts = (0..count)
        .map(|_| {
            assert_eq!(&zip[at..at + 4], b"PK\x01\x02");
            let (crc, size, length) = (long(zip, at + 16), long(zip, at + 24), word(zip, at + 28));
            let start = long(zip, at + 42);
            assert_eq!(start, expected, "no gaps");
            assert_eq!(&zip[start..start + 4], b"PK\x03\x04");
            // Version, flags, method, time, date, CRC, sizes and name length.
            assert_eq!(zip[start + 4..start + 30], zip[at + 6..at + 32]);
            assert_eq!((word(zip, at + 10), long(zip, at + 20)), (0, size));
            let name = &zip[at + 46..at + 46 + length];
            assert_eq!(name, &zip[start + 30..start + 30 + length]);
            let data = &zip[start + 30 + length..][..size];
            let sum = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC).checksum(data);
            assert_eq!(sum as usize, crc);
            expected = start + 30 + length + size;
            at += 46 + length;
            let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
            (text(name), text(data))
        })
        .collect();
    assert_eq!((at, expected), (end, long(zip, end + 16)));
    parts
}

/// Tags close in order, and no placeholder is left.
fn well_formed(name: &str, xml: &str) {
    assert!(!xml.contains(|c: char| c < ' '), "{name}");
    let mut open = Vec::new();
    for tag in xml.split('<').skip(1) {
        let (tag, text) = tag.split_once('>').unwrap();
        assert!(!text.contains('>') && tag.matches('"').count() % 2 == 0);
        if let Some(closed) = tag.strip_prefix('/') {
            assert_eq!(open.pop(), Some(closed), "{name}");
        } else if !tag.ends_with(['/', '?']) {
            open.push(tag.split(' ').next().unwrap());
        }
    }
    assert!(open.is_empty(), "{name}: {open:?}");
}

/// The four numbers of every row under the headings.
fn cells(sheet: &str) -> Vec<[f64; 4]> {
    let rows = sheet.split("<row>").skip(2);
    rows.map(|row| {
        let mut values = row
            .split("<v>")
            .skip(1)
            .map(|cell| cell.split('<').next().unwrap().parse().unwrap());
        let row = core::array::from_fn(|_| values.next().unwrap());
        assert!(values.next().is_none());
        row
    })
    .collect()
}

/// Export `flash`, keep the workbook as `name` and the drive beside it, and
/// return its parts.
fn export(flash: &Flash, name: &str) -> Vec<(String, String)> {
    let disk = Disk::new(slices(flash)).with_workbook();
    let files = files(&disk);
    let names: Vec<_> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["MEDIDAS.CSV", "MEDIDAS.xlsx"]);
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(folder.join(name), &files[1].1).unwrap();
    let drive: Vec<u8> = (0..BLOCKS as usize)
        .flat_map(|lba| block(&disk, lba))
        .collect();
    std::fs::write(folder.join(name).with_extension("img"), drive).unwrap();
    let parts = unzip(&files[1].1);
    for (name, xml) in &parts {
        well_formed(name, xml);
    }

    // The same rows as in the CSV.
    let csv = String::from_utf8(files[0].1.clone()).unwrap();
    let sheet = &parts[5].1;
    let rows = cells(sheet);
    assert_eq!(rows.len(), csv.lines().count() - 1);
    for (line, row) in csv.lines().skip(1).zip(&rows) {
        let mut numbers = line
            .split(';')
            .map(|number| number.replace(',', ".").parse::<f64>().unwrap());
        assert!((numbers.next().unwrap() - row[0] * 86_400.0).abs() < 0.001);
        assert_eq!(numbers.collect::<Vec<_>>(), row[1..]);
    }
    parts
}

#[test]
fn a_full_recording_becomes_a_workbook_with_three_charts() {
    let flash = record(CAPACITY, CsvInterval::default(), charge);
    let parts = export(&flash, "full.xlsx");
    let size: usize = parts
        .iter()
        .map(|(name, xml)| 76 + 2 * name.len() + xml.len())
        .sum();
    assert!(size + 22 <= most(CAPACITY));
    let last = CAPACITY + 1;
    for (chart, (title, column)) in [
        ("Voltaje (V)", 'B'),
        ("Corriente (A)", 'C'),
        ("Potencia (W)", 'D'),
    ]
    .into_iter()
    .enumerate()
    {
        let (name, xml) = &parts[9 + chart];
        assert_eq!(*name, format!("xl/charts/chart{}.xml", chart + 1));
        assert!(xml.contains(&format!("<a:t>{title}</a:t>")));
        assert!(xml.contains(&format!("<c:f>Medidas!$A$2:$A${last}</c:f>")));
        assert!(xml.contains(&format!("<c:f>Medidas!${column}$2:${column}${last}</c:f>")));
        assert!(parts[5].1.contains(&format!("<t>{title}</t>")));
        assert!(parts[7].1.contains(&format!("r:id=\"rId{}\"", chart + 1)));
        assert!(
            parts[8]
                .1
                .contains(&format!("../charts/chart{}.xml", chart + 1))
        );
        assert!(
            parts[0]
                .1
                .contains(&format!("/xl/charts/chart{}.xml", chart + 1))
        );
    }
}

#[test]
fn short_recordings_and_other_paces_export_too() {
    let one = record(1, CsvInterval::default(), |_| (5096, 22));
    let parts = export(&one, "one.xlsx");
    assert_eq!(cells(&parts[5].1), [[0.0, 5.096, 0.022, 0.112]]);
    // An axis needs some length, even for a single reading.
    assert!(parts[9].1.contains("<c:max val=\"0.00001157\"/>"));

    let hour = record(1201, CsvInterval::default(), charge);
    let parts = export(&hour, "hour.xlsx");
    // An hour long, with a mark every ten minutes.
    assert!(parts[9].1.contains("<c:max val=\"0.04166667\"/>"));
    assert!(parts[9].1.contains("<c:majorUnit val=\"0.00694444\"/>"));

    for every in CsvInterval::ALL {
        export(
            &record(CAPACITY, every, charge),
            &format!("every{}.xlsx", every.seconds()),
        );
    }
}

#[test]
fn any_piece_of_the_workbook_reads_the_same() {
    let flash = record(40, CsvInterval::default(), charge);
    let disk = Disk::new(slices(&flash));
    let book = Book::new(&disk).unwrap();
    let mut whole = vec![0; book.size()];
    book.read(&disk, 0, &mut whole);
    for length in [1, 13, 64, 121, 512, 4096] {
        // Start in odd places too, and go past the end.
        for from in (0..whole.len()).step_by(length.max(97)) {
            let mut piece = vec![0xa5; length];
            book.read(&disk, from, &mut piece);
            let end = whole.len().min(from + length);
            assert_eq!(piece[..end - from], whole[from..end], "{from} {length}");
            assert!(piece[end - from..].iter().all(|byte| *byte == 0xa5));
        }
    }
}

#[test]
fn nothing_recorded_offers_no_workbook() {
    let flash = [[255; SECTOR]; SECTORS];
    let disk = Disk::new(slices(&flash)).with_workbook();
    assert!(Book::new(&disk).is_none());
    let files = files(&disk);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].0, "MEDIDAS.CSV");
    assert_eq!(files[0].1.iter().filter(|byte| **byte == b'\n').count(), 1);
}
