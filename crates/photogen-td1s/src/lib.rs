//! Reading a BIQU AJAX TD1S, a meter a filament strand is pushed through,
//! which gives the filament's transmission distance (TD) and a color.
//!
//! What the meter sends is understood here with no I/O, so that this part
//! builds for the browser too; its serial port is behind the `serial`
//! feature ([`serial`]). Lines can come from anything that reads
//! ([`Meter`]), which is how all of this is tested without the device.
//!
//! What is known of the meter comes from reading an unofficial reader of it
//! (github.com/j-mak/biqu-td1s, MIT), not from the maker, and has not yet
//! been checked against the device: it is a USB serial device (vendor
//! 0xE4B2, product 0x0045) at 115200 baud that sends lines of text. A
//! reading is a line of at least six comma-separated fields, the fifth the
//! TD as a decimal and the sixth six hex digits of color, with or without
//! `#`, as in `5856212600,,,,3.7,7A2938`. What the first four fields mean
//! is not known, so the whole line is kept. Other lines, such as
//! `clearScreen`, are messages for the meter's own screen.

use std::collections::VecDeque;
use std::io::{ErrorKind, Read};

use photogen_core::color::parse_hex;
use photogen_core::filament;

#[cfg(feature = "serial")]
pub mod serial;

/// The meter's USB vendor id.
pub const VENDOR_ID: u16 = 0xE4B2;
/// The meter's USB product id.
pub const PRODUCT_ID: u16 = 0x0045;
/// The speed of its serial line.
pub const BAUD_RATE: u32 = 115_200;

/// One reading as the meter sent it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// Transmission distance in mm.
    pub td_mm: f64,
    /// sRGB.
    pub color: [u8; 3],
    /// The line it came in, without its line ending.
    pub line: String,
}

impl Reading {
    /// The reading as a filament keeps it, taken at `taken` (RFC 3339, UTC).
    pub fn taken(self, taken: String) -> filament::Reading {
        filament::Reading { td_mm: self.td_mm, color: self.color, taken, line: self.line }
    }
}

/// What one line from the meter says.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Reading(Reading),
    /// A line that is not a reading, such as `clearScreen`.
    Message(String),
    /// A line shaped like a reading whose values do not read.
    Unreadable { line: String, why: String },
}

impl Heard {
    /// The line as it came, without its line ending.
    pub fn line(&self) -> &str {
        match self {
            Heard::Reading(reading) => &reading.line,
            Heard::Message(line) | Heard::Unreadable { line, .. } => line,
        }
    }
}

/// What a line from the meter says. Spaces and line endings around it, and
/// around each field, are ignored.
pub fn parse_line(line: &str) -> Heard {
    let line = line.trim();
    if !line.contains(',') {
        return Heard::Message(line.to_string());
    }
    let unreadable = |why: String| Heard::Unreadable { line: line.to_string(), why };
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();
    if fields.len() < 6 {
        return unreadable(format!("it has {} fields, and a reading has at least six", fields.len()));
    }
    let td_mm = match fields[4].parse::<f64>() {
        Ok(td) if td.is_finite() && td >= 0.0 => td,
        _ => return unreadable(format!("its fifth field, {:?}, is not a TD", fields[4])),
    };
    let color = match parse_hex(fields[5]) {
        Ok(color) if fields[5].trim_start_matches('#').chars().all(|c| c.is_ascii_hexdigit()) => color,
        _ => return unreadable(format!("its sixth field, {:?}, is not a color of six hex digits", fields[5])),
    };
    Heard::Reading(Reading { td_mm, color, line: line.to_string() })
}

/// The longest stretch kept without a line ending; past it the text is
/// taken as a line, so that a meter that never ends its lines is still
/// heard.
const LONGEST_LINE: usize = 4096;

/// Lines out of bytes as they arrive, however the bytes are split between
/// reads. A line ends at `\n` or `\r`; blank lines are skipped, and bytes
/// that are not UTF-8 are replaced.
#[derive(Clone, Debug, Default)]
pub struct Lines {
    partial: Vec<u8>,
}

impl Lines {
    /// The lines that `bytes` complete.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        for &byte in bytes {
            if byte == b'\n' || byte == b'\r' {
                self.end_line(&mut lines);
            } else {
                self.partial.push(byte);
                if self.partial.len() >= LONGEST_LINE {
                    self.end_line(&mut lines);
                }
            }
        }
        lines
    }

    /// Bytes received since the last line ended.
    pub fn pending(&self) -> &[u8] {
        &self.partial
    }

    fn end_line(&mut self, lines: &mut Vec<String>) {
        let text = String::from_utf8_lossy(&self.partial).trim().to_string();
        self.partial.clear();
        if !text.is_empty() {
            lines.push(text);
        }
    }
}

/// What one read from the meter brought.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Received {
    /// The bytes as they came, for showing someone finding out what the
    /// meter sends. Empty when the read waited and nothing came.
    pub bytes: Vec<u8>,
    /// What each line those bytes completed says.
    pub heard: Vec<Heard>,
}

/// The meter at the far end of anything that reads: its serial port, or for
/// tests and replays a file of what it once sent.
pub struct Meter<R> {
    source: R,
    lines: Lines,
}

impl<R: Read> Meter<R> {
    pub fn new(source: R) -> Self {
        Self { source, lines: Lines::default() }
    }

    /// Reads once, waiting as long as the source waits. An empty
    /// [`Received`] when the read timed out; `None` once the source has
    /// ended, as a port does when the meter is unplugged.
    pub fn receive(&mut self) -> std::io::Result<Option<Received>> {
        let mut buffer = [0u8; 512];
        match self.source.read(&mut buffer) {
            Ok(0) => {
                // A last line without an ending still counts.
                let mut last = Vec::new();
                self.lines.end_line(&mut last);
                match last.is_empty() {
                    true => Ok(None),
                    false => Ok(Some(Received { bytes: Vec::new(), heard: last.iter().map(|l| parse_line(l)).collect() })),
                }
            }
            Ok(n) => {
                let heard = self.lines.push(&buffer[..n]).iter().map(|l| parse_line(l)).collect();
                Ok(Some(Received { bytes: buffer[..n].to_vec(), heard }))
            }
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                Ok(Some(Received::default()))
            }
            Err(e) => Err(e),
        }
    }

    /// Bytes received since the last line ended.
    pub fn pending(&self) -> &[u8] {
        self.lines.pending()
    }
}

/// A serial port on this machine, as the system lists it, without opening
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    /// Its USB vendor and product ids, when it is a USB device.
    pub usb: Option<(u16, u16)>,
    /// What kind of port it is, in words, as listed: "USB", "Bluetooth"…
    pub kind: String,
}

/// Where the meter is, found by its USB ids among the ports listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The meter's port, if one is the meter.
    pub port: Option<String>,
    /// Every serial port on this machine.
    pub ports: Vec<Port>,
    /// Why the meter's port could not be found or picked, when it could not.
    pub note: Option<String>,
}

impl Found {
    /// Picks the meter's port from those listed, by its USB ids. More than
    /// one meter: the first, with a note.
    pub fn among(ports: Vec<Port>) -> Self {
        let meters: Vec<&Port> = ports.iter().filter(|p| p.usb == Some((VENDOR_ID, PRODUCT_ID))).collect();
        let port = meters.first().map(|p| p.name.clone());
        let note = match meters.len() {
            0 if ports.is_empty() => Some("there are no serial ports on this machine".to_string()),
            0 => Some(format!("no port is a TD1S (USB {VENDOR_ID:04X}:{PRODUCT_ID:04X}); name one to read it anyway")),
            1 => None,
            n => Some(format!("{n} ports are TD1S meters; reading the first, {}", meters[0].name)),
        };
        Self { port, ports, note }
    }

    /// The ports listed, in words: `COM3 (Bluetooth), COM5 (USB E4B2:0045)`.
    pub fn ports_in_words(&self) -> String {
        if self.ports.is_empty() {
            return "none".into();
        }
        let words: Vec<String> = self
            .ports
            .iter()
            .map(|p| match p.usb {
                Some((vendor, product)) => format!("{} ({} {vendor:04X}:{product:04X})", p.name, p.kind),
                None => format!("{} ({})", p.name, p.kind),
            })
            .collect();
        words.join(", ")
    }
}

/// The order ports are listed in: by name, a number at the end counted as
/// a number, so that COM3 comes before COM10.
pub fn port_order(name: &str) -> (String, u64, String) {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (stem.to_string(), name[stem.len()..].parse().unwrap_or(0), name.to_string())
}

/// A time in seconds since 1970 as RFC 3339 in UTC, such as
/// `2026-12-10T14:03:05Z`.
pub fn timestamp(unix_seconds: u64) -> String {
    // Days to a civil date, for the proleptic Gregorian calendar.
    let days = (unix_seconds / 86_400) as i64;
    let seconds = unix_seconds % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// Text received, with line endings and other control characters shown,
/// for someone finding out what the meter sends.
pub fn shown(bytes: &[u8]) -> String {
    format!("{:?}", String::from_utf8_lossy(bytes))
}

/// Lines of a file once received from a meter, read back as from the meter.
pub fn replay(text: &str) -> Meter<std::io::Cursor<Vec<u8>>> {
    Meter::new(std::io::Cursor::new(text.as_bytes().to_vec()))
}

/// Reads from a list of chunks, one per read, with a wait (a timed-out
/// read) wherever a chunk is empty: a stand-in for a serial port.
pub struct Chunks(pub VecDeque<Vec<u8>>);

impl Read for Chunks {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.0.pop_front() {
            None => Ok(0),
            Some(chunk) if chunk.is_empty() => Err(ErrorKind::TimedOut.into()),
            Some(mut chunk) => {
                let n = chunk.len().min(buf.len());
                buf[..n].copy_from_slice(&chunk[..n]);
                if n < chunk.len() {
                    self.0.push_front(chunk.split_off(n));
                }
                Ok(n)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(td_mm: f64, color: [u8; 3], line: &str) -> Heard {
        Heard::Reading(Reading { td_mm, color, line: line.into() })
    }

    #[test]
    fn readings_are_read_with_or_without_a_hash() {
        assert_eq!(parse_line("5856212600,,,,3.7,7A2938"), reading(3.7, [0x7a, 0x29, 0x38], "5856212600,,,,3.7,7A2938"));
        assert_eq!(parse_line(" 1,2,3,4, 0.45 ,#ffffff,extra\r\n"), reading(0.45, [255; 3], "1,2,3,4, 0.45 ,#ffffff,extra"));
        assert_eq!(parse_line(",,,,12,000000"), reading(12.0, [0; 3], ",,,,12,000000"));
    }

    #[test]
    fn messages_are_told_from_readings() {
        assert_eq!(parse_line("clearScreen\r"), Heard::Message("clearScreen".into()));
        assert_eq!(parse_line(""), Heard::Message(String::new()));
    }

    #[test]
    fn malformed_readings_say_why() {
        for line in ["1,2,3", "5856212600,,,,abc,7A2938", "1,,,,-1,7A2938", "1,,,,NaN,7A2938", "1,,,,3.7,7A29", "1,,,,3.7,+A2938", "1,,,,3.7,zz2938"] {
            let Heard::Unreadable { line: kept, why } = parse_line(line) else { panic!("{line} read as something") };
            assert_eq!(kept, line);
            assert!(!why.is_empty());
        }
    }

    #[test]
    fn a_reading_split_across_reads_is_heard_once_whole() {
        let chunks = ["58562", "12600,,,,3", ".7,7A", "2938\r", "\nclear", "", "Screen\n1,,,,0.9,#101010\n"];
        let mut meter = Meter::new(Chunks(chunks.iter().map(|c| c.as_bytes().to_vec()).collect()));
        let mut heard = Vec::new();
        let mut waits = 0;
        while let Some(received) = meter.receive().unwrap() {
            waits += usize::from(received.bytes.is_empty());
            heard.extend(received.heard);
        }
        assert_eq!(waits, 1, "a timed-out read is a wait, not the end");
        assert_eq!(
            heard,
            [
                reading(3.7, [0x7a, 0x29, 0x38], "5856212600,,,,3.7,7A2938"),
                Heard::Message("clearScreen".into()),
                reading(0.9, [16; 3], "1,,,,0.9,#101010"),
            ]
        );
    }

    #[test]
    fn a_last_line_without_an_ending_is_heard_and_endless_text_is_cut() {
        let mut meter = replay("clearScreen\n1,,,,2.5,00ff00");
        let mut heard = Vec::new();
        while let Some(received) = meter.receive().unwrap() {
            heard.extend(received.heard);
        }
        assert_eq!(heard.last(), Some(&reading(2.5, [0, 255, 0], "1,,,,2.5,00ff00")));

        let mut lines = Lines::default();
        assert!(lines.push(&vec![b'x'; LONGEST_LINE - 1]).is_empty());
        assert_eq!(lines.pending().len(), LONGEST_LINE - 1);
        assert_eq!(lines.push(b"x").len(), 1);
        assert!(lines.pending().is_empty());
    }

    #[test]
    fn the_meter_is_found_by_its_usb_ids() {
        let port = |name: &str, usb, kind: &str| Port { name: name.into(), usb, kind: kind.into() };
        let bluetooth = port("COM3", None, "Bluetooth");
        let meter = port("COM7", Some((VENDOR_ID, PRODUCT_ID)), "USB");
        let other = port("COM4", Some((0x1a86, 0x7523)), "USB");
        let found = Found::among(vec![bluetooth.clone(), other.clone(), meter.clone()]);
        assert_eq!((found.port.as_deref(), found.note.as_deref()), (Some("COM7"), None));
        assert_eq!(found.ports_in_words(), "COM3 (Bluetooth), COM4 (USB 1A86:7523), COM7 (USB E4B2:0045)");

        let missing = Found::among(vec![bluetooth, other]);
        assert!(missing.port.is_none() && missing.note.unwrap().contains("E4B2:0045"));
        let two = Found::among(vec![meter.clone(), Port { name: "COM8".into(), ..meter }]);
        assert_eq!(two.port.as_deref(), Some("COM7"));
        assert!(two.note.unwrap().starts_with("2 ports"));
        assert_eq!(Found::among(Vec::new()).ports_in_words(), "none");
        let mut names = ["COM10", "COM3", "/dev/ttyACM1", "COM5"];
        names.sort_by_key(|n| port_order(n));
        assert_eq!(names, ["/dev/ttyACM1", "COM3", "COM5", "COM10"]);
    }

    #[test]
    fn times_are_written_as_rfc_3339() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(timestamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(timestamp(1_796_911_385), "2026-12-10T14:03:05Z");
    }

    /// The user's first log from the meter: one spool (Panchroma Translucent
    /// Cyan, library TD 5.3) read eight times, two `clearScreen` lines
    /// before each reading (docs/findings.md, 2026-12-10).
    const FIRST_LOG: [&str; 8] = [
        "50591149876,,,,11.1,665E96",
        "51805838229,,,,5.3,2B74F9",
        "52416587514,,,,5.4,2A73F6",
        "53085622368,,,,100,5B486D",
        "55713881523,,,,5.3,2A71F2",
        "56714637104,,,,5.3,2B72F4",
        "57413461233,,,,5.4,2B74F9",
        "58076283358,,,,5.4,2B72F5",
    ];

    #[test]
    fn the_first_log_replayed_in_pieces_settles_on_six_readings() {
        // Sent as the meter's port handed it over: a line's first letter
        // apart from the rest.
        let mut chunks = VecDeque::new();
        for line in FIRST_LOG {
            for piece in ["c", "learScreen\n", "clearScreen\n"] {
                chunks.push_back(piece.as_bytes().to_vec());
            }
            chunks.push_back(format!("{line}\n").into_bytes());
        }
        let mut meter = Meter::new(Chunks(chunks));
        let (mut lines, mut readings) = (Vec::new(), Vec::new());
        while let Some(received) = meter.receive().unwrap() {
            for heard in received.heard {
                lines.push(heard.line().to_string());
                if let Heard::Reading(r) = heard {
                    readings.push(r.taken(String::new()));
                }
            }
        }
        assert_eq!(lines.len(), 24, "every line whole, messages included");
        assert_eq!(lines.iter().filter(|l| *l == "clearScreen").count(), 16);
        let agreed = photogen_core::filament::agreement(&readings, photogen_core::filament::READINGS_TO_AGREE).unwrap();
        assert_eq!((agreed.agreeing.len(), agreed.set_aside.as_slice()), (6, &[0, 3][..]));
        assert_eq!((agreed.td_mm, agreed.color), (5.3, [0x2b, 0x72, 0xf5]));
        assert!(readings[3].at_ceiling());
    }

    #[test]
    fn a_reading_is_kept_with_when_it_was_taken() {
        let Heard::Reading(r) = parse_line("5856212600,,,,3.7,7A2938") else { panic!() };
        let kept = r.taken("2026-12-10T14:03:05Z".into());
        assert_eq!((kept.td_mm, kept.color, kept.line.as_str()), (3.7, [0x7a, 0x29, 0x38], "5856212600,,,,3.7,7A2938"));
        assert_eq!(shown(b"a\r\n"), r#""a\r\n""#);
    }
}
