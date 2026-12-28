//! The saved CSV recording as an Excel workbook: a summary with a chart each for
//! volts, amps, watts and the charge so far, and a sheet with every row. Nothing
//! is stored: every read writes the bytes asked for again, from flash. An XLSX is a
//! ZIP of XML files, which may be stored without compression, so all positions
//! follow from the number of rows.
use core::cell::Cell;

use crate::csv_lite::{Disk, digits};

/// Relationships in this order: the parts of the ZIP.
const NAMES: [&str; 14] = [
    "[Content_Types].xml",
    "_rels/.rels",
    "xl/workbook.xml",
    "xl/_rels/workbook.xml.rels",
    "xl/styles.xml",
    "xl/worksheets/sheet1.xml",
    "xl/worksheets/sheet2.xml",
    "xl/worksheets/_rels/sheet1.xml.rels",
    "xl/drawings/drawing1.xml",
    "xl/drawings/_rels/drawing1.xml.rels",
    "xl/charts/chart1.xml",
    "xl/charts/chart2.xml",
    "xl/charts/chart3.xml",
    "xl/charts/chart4.xml",
];
const SUMMARY: usize = 5;
const SHEET: usize = 6;
const CHARTS: usize = 10;
/// The charts, which are also the columns from B: title and line color. The
/// colors stay apart for color-blind readers too.
const SERIES: [(&str, &str); 4] = [
    ("Voltaje (V)", "F2A600"),
    ("Corriente (A)", "257DE0"),
    ("Potencia (W)", "008A17"),
    ("Carga (mAh)", "EE7FAC"),
];

/// Control characters stand for what repeats or depends on the recording; see
/// [`Out::fill`]. Each part is its head, the middle once per chart, and its tail.
const PARTS: [[&str; 3]; CHARTS + 1] = [
    [
        "\x0e<Types xmlns=\"\x01package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"\x0fspreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"\x0fspreadsheetml.styles+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"\x0fspreadsheetml.worksheet+xml\"/>\
<Override PartName=\"/xl/worksheets/sheet2.xml\" ContentType=\"\x0fspreadsheetml.worksheet+xml\"/>\
<Override PartName=\"/xl/drawings/drawing1.xml\" ContentType=\"\x0fdrawing+xml\"/>",
        "<Override PartName=\"/xl/charts/chart\x03.xml\" ContentType=\"\x0fdrawingml.chart+xml\"/>",
        "</Types>",
    ],
    [
        "\x10<Relationship Id=\"rId1\" Type=\"\x02/officeDocument\" Target=\"xl/workbook.xml\"/>",
        "",
        "</Relationships>",
    ],
    [
        "\x0e<workbook xmlns=\"\x01spreadsheetml/2006/main\" xmlns:r=\"\x02\">\
<bookViews><workbookView/></bookViews>\
<sheets><sheet name=\"Resumen\" sheetId=\"1\" r:id=\"rId1\"/>\
<sheet name=\"Medidas\" sheetId=\"2\" r:id=\"rId2\"/></sheets></workbook>",
        "",
        "",
    ],
    [
        "\x10<Relationship Id=\"rId1\" Type=\"\x02/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
<Relationship Id=\"rId2\" Type=\"\x02/worksheet\" Target=\"worksheets/sheet2.xml\"/>\
<Relationship Id=\"rId3\" Type=\"\x02/styles\" Target=\"styles.xml\"/>",
        "",
        "</Relationships>",
    ],
    // Cell styles: 1 is elapsed time, 2 three decimals, 3 bold, 4 one decimal,
    // 5 bold over a column of numbers, 6 no decimals and 7 percent.
    [
        "\x0e<styleSheet xmlns=\"\x01spreadsheetml/2006/main\">\
<numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"0.000\"/>\
<numFmt numFmtId=\"165\" formatCode=\"#,##0.0\"/></numFmts>\
<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font>\
<font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
<fill><patternFill patternType=\"gray125\"/></fill></fills>\
<borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf/></cellStyleXfs>\
<cellXfs count=\"8\"><xf/><xf numFmtId=\"46\" applyNumberFormat=\"1\"/>\
<xf numFmtId=\"164\" applyNumberFormat=\"1\"/><xf fontId=\"1\" applyFont=\"1\"/>\
<xf numFmtId=\"165\" applyNumberFormat=\"1\"/><xf fontId=\"1\" applyFont=\"1\" applyAlignment=\"1\">\
<alignment horizontal=\"right\"/></xf><xf numFmtId=\"3\" applyNumberFormat=\"1\"/>\
<xf numFmtId=\"9\" applyNumberFormat=\"1\"/></cellXfs></styleSheet>",
        "",
        "",
    ],
    // The summary: totals, the battery's share of them by the two cells under it,
    // which can be changed, and then the highest and average of each measure.
    [
        "\x0e<worksheet xmlns=\"\x01spreadsheetml/2006/main\" xmlns:r=\"\x02\"><sheetViews>\
<sheetView showGridLines=\"0\" tabSelected=\"1\" workbookViewId=\"0\"/></sheetViews>\
<cols><col min=\"1\" max=\"3\" width=\"23\" customWidth=\"1\"/></cols><sheetData>\
<row>\x16Duración\x17<c s=\"1\"><v>\x11</v></c></row>\
<row>\x16Carga (mAh)\x17<c s=\"4\"><v>\x12</v></c></row>\
<row>\x16Energía (Wh)\x17<c s=\"2\"><v>\x13</v></c></row>\
<row>\x16Batería estimada (mAh)\x17<c s=\"6\"><f>B3*1000*B5/B6</f><v>\x1a</v></c></row>\
<row>\x16Rendimiento\x17<c s=\"7\"><v>0.85</v></c>\x19editable\x17</row>\
<row>\x16Voltaje de celda (V)\x17<c><v>3.7</v></c>\x19editable\x17</row>\
<row><c/>\x19Máximo\x17\x19Media\x17</row>",
        "<row>\x16\x04\x17<c s=\"2\"><v>\x14</v></c><c s=\"2\"><v>\x15</v></c></row>",
        "</sheetData><drawing r:id=\"rId1\"/></worksheet>",
    ],
    // The rows go before the tail.
    [
        "\x0e<worksheet xmlns=\"\x01spreadsheetml/2006/main\"><sheetViews>\
<sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/>\
</sheetView></sheetViews><cols><col min=\"1\" max=\"5\" width=\"14\" customWidth=\"1\"/></cols>\
<sheetData><row>\x19Tiempo\x17",
        "\x19\x04\x17",
        "</sheetData></worksheet>",
    ],
    [
        "\x10<Relationship Id=\"rId1\" Type=\"\x02/drawing\" Target=\"../drawings/drawing1.xml\"/>",
        "",
        "</Relationships>",
    ],
    [
        "\x0e<xdr:wsDr xmlns:xdr=\"\x01drawingml/2006/spreadsheetDrawing\" \
xmlns:a=\"\x01drawingml/2006/main\" xmlns:r=\"\x02\" xmlns:c=\"\x01drawingml/2006/chart\">",
        "<xdr:oneCellAnchor><xdr:from><xdr:col>\x18</xdr:col><xdr:colOff>0</xdr:colOff>\
<xdr:row>\x0c</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"6400800\" cy=\"2667000\"/>\
<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"\x03\" name=\"\x04\"/>\
<xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>\
<xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm>\
<a:graphic><a:graphicData uri=\"\x01drawingml/2006/chart\"><c:chart r:id=\"rId\x03\"/></a:graphicData>\
</a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:oneCellAnchor>",
        "</xdr:wsDr>",
    ],
    [
        "\x10",
        "<Relationship Id=\"rId\x03\" Type=\"\x02/chart\" Target=\"../charts/chart\x03.xml\"/>",
        "</Relationships>",
    ],
    [
        "\x0e<c:chartSpace xmlns:c=\"\x01drawingml/2006/chart\" xmlns:a=\"\x01drawingml/2006/main\">\
<c:roundedCorners val=\"0\"/><c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r>\
<a:rPr lang=\"es-ES\" sz=\"1200\"/><a:t>\x04</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>\
<c:autoTitleDeleted val=\"0\"/><c:plotArea><c:layout/><c:scatterChart><c:scatterStyle val=\"lineMarker\"/>\
<c:varyColors val=\"0\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>\
<c:spPr><a:ln w=\"19050\" cap=\"rnd\"><a:solidFill><a:srgbClr val=\"\x05\"/></a:solidFill><a:round/></a:ln></c:spPr>\
<c:marker><c:symbol val=\"none\"/></c:marker>\
<c:xVal><c:numRef><c:f>Medidas!$A$2:$A$\x07</c:f></c:numRef></c:xVal>\
<c:yVal><c:numRef><c:f>Medidas!$\x06$2:$\x06$\x07</c:f></c:numRef></c:yVal>\
<c:smooth val=\"0\"/></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:scatterChart>\
<c:valAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/><c:max val=\"\x08\"/><c:min val=\"0\"/></c:scaling>\
<c:delete val=\"0\"/><c:axPos val=\"b\"/><c:numFmt formatCode=\"[h]:mm:ss\" sourceLinked=\"0\"/>\
<c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"low\"/><c:crossAx val=\"2\"/>\
<c:crosses val=\"autoZero\"/><c:crossBetween val=\"midCat\"/><c:majorUnit val=\"\x0b\"/></c:valAx>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling>\
<c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines><c:spPr><a:ln w=\"6350\"><a:solidFill>\
<a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>\
<c:numFmt formatCode=\"General\" sourceLinked=\"0\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/>\
<c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"1\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"midCat\"/></c:valAx>\
</c:plotArea><c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>",
        "",
        "",
    ],
];

/// One reading. The width is fixed, so any row is found without the ones before.
const ROW: &[u8; 150] = b"<row><c s=\"1\"><v>0.00000000</v></c><c s=\"2\"><v>00.000</v></c>\
<c s=\"2\"><v>00.000</v></c><c s=\"2\"><v>0000.000</v></c><c s=\"4\"><v>0000000.0</v></c></row>";
/// Where its numbers are.
const FIELDS: [(usize, usize); 5] = [(17, 27), (47, 53), (73, 79), (99, 107), (127, 136)];
/// More than everything but the rows takes.
const FIXED: usize = 20 * 1024;
/// The most bytes a workbook of `rows` readings takes.
pub const fn most(rows: usize) -> usize {
    rows * ROW.len() + FIXED
}

/// The seconds between two marks of the time axis: the first that needs no more
/// than eight.
const STEPS: [u32; 15] = [
    5, 10, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14_400, 21_600, 28_800, 43_200,
];

/// Excel's time, days, in units of 1e-8.
fn days(seconds: u32) -> u32 {
    ((u64::from(seconds) * 100_000_000 + 43_200) / 86_400) as u32
}

const CRC: [u32; 16] = {
    let mut table = [0; 16];
    let mut i = 0;
    while i < 16 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 4 {
            crc = crc >> 1 ^ if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// Takes the workbook's bytes in order, and keeps the ones in `window` or, with
/// none, the CRC-32 of all.
struct Out<'a> {
    at: usize,
    from: usize,
    window: &'a mut [u8],
    crc: u32,
}

impl Out<'_> {
    /// Nothing of the next `len` bytes is wanted, so they need not be written.
    fn skips(&self, len: usize) -> bool {
        !self.window.is_empty()
            && (self.at + len <= self.from || self.at >= self.from + self.window.len())
    }

    fn put(&mut self, bytes: &[u8]) {
        if self.window.is_empty() {
            for &byte in bytes {
                self.crc ^= u32::from(byte);
                self.crc = self.crc >> 4 ^ CRC[(self.crc & 15) as usize];
                self.crc = self.crc >> 4 ^ CRC[(self.crc & 15) as usize];
            }
        } else if !self.skips(bytes.len()) {
            for (i, &byte) in bytes.iter().enumerate() {
                if let Some(to) = self.window.get_mut((self.at + i).wrapping_sub(self.from)) {
                    *to = byte;
                }
            }
        }
        self.at += bytes.len();
    }

    fn words(&mut self, words: &[u16]) {
        for word in words {
            self.put(&word.to_le_bytes());
        }
    }

    /// Write `template` for chart `index`, with each control character replaced.
    fn fill(&mut self, template: &str, book: &Book, index: usize) {
        let mut rest = template.as_bytes();
        while !rest.is_empty() {
            let plain = rest.iter().position(|b| *b < b' ').unwrap_or(rest.len());
            self.put(&rest[..plain]);
            let Some(&code) = rest.get(plain) else { break };
            rest = &rest[plain + 1..];
            let (title, color) = SERIES[index];
            let mut number = [b'0'; 10];
            number[1] = b'.';
            match code {
                0x01 => self.put(b"http://schemas.openxmlformats.org/"),
                0x02 => self.fill("\x01officeDocument/2006/relationships", book, index),
                0x03 => self.put(&[b'1' + index as u8]),
                0x04 => self.put(title.as_bytes()),
                0x05 => self.put(color.as_bytes()),
                0x06 => self.put(&[b'B' + index as u8]),
                // The last row, under the headings.
                0x07 => {
                    digits(&mut number[2..], book.summary.rows + 1);
                    let zeros = number[2..].iter().take_while(|d| **d == b'0').count();
                    self.put(&number[2 + zeros..]);
                }
                0x08 | 0x0b | 0x11 => {
                    let last = book.summary.last.max(1);
                    let step = STEPS.into_iter().find(|step| last <= step * 8);
                    let marks = step.unwrap_or(STEPS[STEPS.len() - 1]);
                    let seconds = match code {
                        0x08 => last,
                        0x0b => marks,
                        _ => book.summary.last,
                    };
                    digits(&mut number, days(seconds));
                    self.put(&number);
                }
                0x12..=0x15 => {
                    let mut number = *b"0000000.000";
                    let value = match code {
                        0x12 => book.summary.charge,
                        0x13 => book.summary.energy,
                        0x14 => book.summary.highest[index],
                        _ => book.summary.average[index],
                    };
                    digits(&mut number, value);
                    self.put(&number);
                }
                0x1a => {
                    let mut number = [b'0'; 8];
                    digits(&mut number, book.summary.battery());
                    self.put(&number);
                }
                // Two charts beside each other under the summary, and two more below.
                0x0c => self.put(if index < 2 { b"11" } else { b"26" }),
                0x18 => self.put(if index % 2 == 0 { b"0" } else { b"6" }),
                0x16 => self.put(b"<c s=\"3\" t=\"inlineStr\"><is><t>"),
                0x19 => self.put(b"<c s=\"5\" t=\"inlineStr\"><is><t>"),
                0x17 => self.put(b"</t></is></c>"),
                0x0e => self.put(b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>"),
                0x0f => self.put(b"application/vnd.openxmlformats-officedocument."),
                _ => self.fill(
                    "\x0e<Relationships xmlns=\"\x01package/2006/relationships\">",
                    book,
                    index,
                ),
            }
        }
    }
}

/// What the first rows add up to.
#[derive(Clone, Copy, Default)]
struct Sums {
    rows: usize,
    /// Elapsed seconds of the last of them.
    time: u32,
    /// mA s and uW s.
    charge: u64,
    energy: u64,
}

impl Sums {
    /// Add the next row. It is the average since the one before. After an outage
    /// it only knows the last interval, `every` seconds, so the rest counts as
    /// nothing. The first row is one reading, which took no time.
    fn add(&mut self, (time, mv, ma): (u32, u32, u32), every: u32) {
        if self.rows != 0 {
            let seconds = u64::from(time.saturating_sub(self.time).min(every));
            self.charge += u64::from(ma) * seconds;
            self.energy += u64::from(mv * ma) * seconds;
        }
        self.rows += 1;
        self.time = time;
    }
}

/// What a recording adds up to.
pub struct Summary {
    rows: u32,
    /// Elapsed seconds of the last row.
    pub last: u32,
    /// Thousandths of a mAh and of a Wh.
    pub charge: u32,
    pub energy: u32,
    /// Of mV, mA and mW. The charge has none.
    pub highest: [u32; SERIES.len()],
    pub average: [u32; SERIES.len()],
}

/// Percent of the energy that a battery keeps of what goes in. Chosen: a power
/// bank of 38.5 Wh was measured to take about 45. The workbook lets it be changed.
const KEPT: u64 = 85;
/// Hundredths of a volt: a lithium cell's nominal voltage, which the mAh on a
/// battery's label go by however many cells it has.
const CELL: u64 = 370;

impl Summary {
    /// The mAh a battery charged with this gained, as its label counts them. An
    /// estimate, and only for a charge: the recording does not say which way it went.
    pub fn battery(&self) -> u32 {
        ((u64::from(self.energy) * KEPT + CELL / 2) / CELL) as u32
    }

    /// `None` without readings. Goes through the whole recording.
    pub fn new(disk: &Disk<'_>) -> Option<Self> {
        let mut sums = Sums::default();
        let mut highest = [0; SERIES.len()];
        let mut totals = [0u64; SERIES.len()];
        for reading in (0..disk.len()).map_while(|n| disk.reading(n)) {
            sums.add(reading, disk.every.seconds().into());
            let (_, mv, ma) = reading;
            for (i, value) in [mv, ma, mv * ma / 1000].into_iter().enumerate() {
                highest[i] = value.max(highest[i]);
                totals[i] += u64::from(value);
            }
        }
        if sums.rows == 0 {
            return None;
        }
        let rows = sums.rows as u64;
        Some(Self {
            rows: rows as u32,
            last: sums.time,
            charge: ((sums.charge * 5 + 9) / 18) as u32,
            energy: ((sums.energy + 1_800_000) / 3_600_000) as u32,
            highest,
            average: totals.map(|total| ((total + rows / 2) / rows) as u32),
        })
    }
}

/// The summary, and what the ZIP says of each part before its bytes can be read.
pub struct Book {
    summary: Summary,
    /// Up to the last row written, which is where the next read goes on.
    sums: Cell<Sums>,
    /// Size and CRC-32.
    parts: [(usize, u32); NAMES.len()],
}

impl Book {
    /// `None` without readings: a chart of nothing is no valid workbook.
    /// Writes about 0.8 MB for its CRC.
    pub fn new(disk: &Disk<'_>) -> Option<Self> {
        let mut book = Self {
            summary: Summary::new(disk)?,
            sums: Cell::default(),
            parts: [(0, 0); NAMES.len()],
        };
        for part in 0..NAMES.len() {
            let mut out = Out {
                at: 0,
                from: 0,
                window: &mut [],
                crc: u32::MAX,
            };
            book.part(disk, part, &mut out);
            book.parts[part] = (out.at, !out.crc);
        }
        Some(book)
    }

    pub fn size(&self) -> usize {
        let each = |(name, (size, _)): (&str, &(usize, u32))| 30 + 46 + 2 * name.len() + size;
        22 + NAMES.into_iter().zip(&self.parts).map(each).sum::<usize>()
    }

    fn part(&self, disk: &Disk<'_>, part: usize, out: &mut Out<'_>) {
        let [head, each, tail] = PARTS[part.min(CHARTS)];
        out.fill(head, self, part.saturating_sub(CHARTS));
        // The charge has its total in the summary, not a highest and an average.
        let count = SERIES.len() - usize::from(part == SUMMARY);
        for index in 0..count {
            out.fill(each, self, index);
        }
        if part == SHEET {
            out.put(b"</row>");
            let end = out.at + self.summary.rows as usize * ROW.len();
            // Straight to the first row wanted.
            let mut n = out.from.saturating_sub(out.at) / ROW.len();
            out.at += n * ROW.len();
            while out.at < end && !out.skips(ROW.len()) {
                out.put(&self.row(disk, n));
                n += 1;
            }
            out.at = end;
        }
        out.fill(tail, self, 0);
    }

    fn row(&self, disk: &Disk<'_>, n: usize) -> [u8; ROW.len()] {
        let mut row = *ROW;
        let Some((time, mv, ma)) = disk.reading(n) else {
            return row;
        };
        // A PC reads forward, so this seldom starts over.
        let mut sums = self.sums.get();
        if sums.rows > n + 1 {
            sums = Sums::default();
        }
        while sums.rows <= n
            && let Some(reading) = disk.reading(sums.rows)
        {
            sums.add(reading, disk.every.seconds().into());
        }
        self.sums.set(sums);
        // Tenths of a mAh.
        let charge = ((sums.charge + 180) / 360) as u32;
        let numbers = [days(time), mv, ma, mv * ma / 1000, charge];
        for ((from, to), number) in FIELDS.into_iter().zip(numbers) {
            digits(&mut row[from..to], number);
        }
        row
    }

    /// Write the workbook's bytes from `from` on; the ones past its end stay as
    /// they are.
    pub fn read(&self, disk: &Disk<'_>, from: usize, window: &mut [u8]) {
        let out = &mut Out {
            at: 0,
            from,
            window,
            crc: 0,
        };
        let mut starts = [0; NAMES.len()];
        for (part, name) in NAMES.into_iter().enumerate() {
            starts[part] = out.at;
            out.put(b"PK\x03\x04");
            self.entry(part, out);
            out.put(name.as_bytes());
            let (size, _) = self.parts[part];
            if out.skips(size) {
                out.at += size;
            } else {
                self.part(disk, part, out);
            }
        }
        let directory = out.at;
        for (part, name) in NAMES.into_iter().enumerate() {
            out.put(b"PK\x01\x02");
            out.words(&[20]);
            self.entry(part, out);
            // No comment, first disk, no attributes.
            out.words(&[0; 5]);
            out.put(&(starts[part] as u32).to_le_bytes());
            out.put(name.as_bytes());
        }
        let size = out.at - directory;
        let count = NAMES.len() as u16;
        out.put(b"PK\x05\x06");
        out.words(&[0, 0, count, count]);
        out.put(&(size as u32).to_le_bytes());
        out.put(&(directory as u32).to_le_bytes());
        out.words(&[0]);
    }

    /// The fields that both of a part's headers have: ZIP 2.0, stored as it is,
    /// dated 1 January 1980.
    fn entry(&self, part: usize, out: &mut Out<'_>) {
        let (size, crc) = self.parts[part];
        out.words(&[20, 0, 0, 0, 0x21]);
        for number in [crc, size as u32, size as u32] {
            out.put(&number.to_le_bytes());
        }
        out.words(&[NAMES[part].len() as u16, 0]);
    }
}
