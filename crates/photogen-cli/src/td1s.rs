//! `photogen td1s`, and the meter as `photogen library read` reads it: a
//! BIQU AJAX TD1S found by its USB ids, or a port named, or a file of what
//! a meter once sent.

use std::collections::VecDeque;
use std::io::{BufRead, Read};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Args;
use photogen_core::color::to_hex;
use photogen_td1s::{Heard, Meter, Reading, shown};

#[derive(Args, Clone)]
pub struct MeterArgs {
    /// The meter's serial port, such as COM5 or /dev/ttyACM0 [default: the
    /// port whose USB ids are the TD1S's]
    #[arg(long, value_name = "NAME")]
    pub port: Option<String>,
    /// Give up waiting for a reading after this many seconds [default: wait]
    #[arg(long, value_name = "SECONDS")]
    pub timeout: Option<f64>,
    /// Show every line received from the meter, messages included, as each
    /// one completes, on the error stream: for finding out what it sends
    #[arg(long)]
    pub raw: bool,
    /// Show the bytes as the port hands them over, however a line is split
    /// between them, on the error stream: for when lines never seem to end
    #[arg(long)]
    pub bytes: bool,
    /// Read what a meter sent from this file instead of from the meter, to
    /// try the command without one
    #[arg(long, value_name = "FILE", conflicts_with = "port")]
    pub replay: Option<PathBuf>,
}

#[derive(Args)]
pub struct Td1sArgs {
    #[command(flatten)]
    meter: MeterArgs,
    /// Stop after the first reading
    #[arg(long)]
    once: bool,
}

/// What came while waiting: a reading, or a line the user typed.
pub enum Next {
    Reading(Reading),
    Typed(String),
}

/// The meter being listened to, with readings heard but not yet taken.
pub struct Listener {
    meter: Meter<Box<dyn Read + Send>>,
    waiting: VecDeque<Reading>,
    raw: bool,
    bytes: bool,
    timeout: Option<Duration>,
    replay: bool,
    /// Whether the replayed file has been read to its end.
    ended: bool,
}

impl Listener {
    /// Opens the meter the arguments name, saying where on the error stream.
    pub fn open(args: &MeterArgs) -> Result<Self> {
        let timeout = args.timeout.map(Duration::from_secs_f64);
        let listener =
            |meter, replay| Self { meter, waiting: VecDeque::new(), raw: args.raw, bytes: args.bytes, timeout, replay, ended: false };
        if let Some(path) = &args.replay {
            let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
            let source: Box<dyn Read + Send> = Box::new(std::io::Cursor::new(text.into_bytes()));
            eprintln!("Reading what a meter sent from {}", path.display());
            return Ok(listener(Meter::new(source), true));
        }
        let found = photogen_td1s::serial::find();
        let (port, how) = match (&args.port, &found.port) {
            (Some(port), _) => (port.clone(), "as named"),
            (None, Some(port)) => (port.clone(), "found by its USB ids"),
            (None, None) => bail!(
                "no TD1S found: {}. Serial ports here: {}. Plug the meter in, or name its port with --port",
                found.note.as_deref().unwrap_or("it is not listed"),
                found.ports_in_words()
            ),
        };
        if args.raw || args.bytes || args.port.is_none() {
            eprintln!("Serial ports here: {}", found.ports_in_words());
        }
        if let (None, Some(note)) = (&args.port, &found.note) {
            eprintln!("note: {note}");
        }
        let meter = photogen_td1s::serial::open(&port).with_context(|| format!("opening {port}"))?;
        eprintln!("Listening to the TD1S on {port} ({how}), with DTR and RTS raised");
        Ok(listener(meter, false))
    }

    /// The next reading, waiting at most the timeout from now.
    pub fn next(&mut self) -> Result<Reading> {
        match self.next_or_typed(None)? {
            Next::Reading(reading) => Ok(reading),
            Next::Typed(_) => unreachable!("nothing is typed without a keyboard to type on"),
        }
    }

    /// The next reading, or a line typed meanwhile on `typed`, waiting at
    /// most the timeout from now. Lines that look like readings but do not
    /// read are told on the error stream.
    pub fn next_or_typed(&mut self, typed: Option<&Receiver<String>>) -> Result<Next> {
        let started = Instant::now();
        loop {
            if let Some(reading) = self.waiting.pop_front() {
                return Ok(Next::Reading(reading));
            }
            match typed.map(Receiver::try_recv) {
                Some(Ok(line)) => return Ok(Next::Typed(line)),
                Some(Err(TryRecvError::Empty | TryRecvError::Disconnected)) | None => {}
            }
            if let Some(timeout) = self.timeout
                && started.elapsed() >= timeout
            {
                let pending = self.meter.pending();
                let unfinished = match pending.is_empty() {
                    true => String::new(),
                    false => format!("; {} received with no line ending yet", shown(pending)),
                };
                let hint = match self.raw || self.bytes {
                    true => "",
                    false => ". Run `photogen td1s --raw` to see what it sends",
                };
                bail!("no reading from the TD1S in {:.0} s{unfinished}{hint}", timeout.as_secs_f64());
            }
            let Some(received) = self.meter.receive().context("reading the TD1S")? else {
                match self.replay {
                    true => {
                        self.ended = true;
                        bail!("the replayed file holds no more readings")
                    }
                    false => bail!("the TD1S's port closed: was it unplugged?"),
                }
            };
            if self.bytes && !received.bytes.is_empty() {
                eprintln!("bytes {}", shown(&received.bytes));
            }
            for heard in received.heard {
                if self.raw {
                    let kind = match &heard {
                        Heard::Reading(_) => "a reading",
                        Heard::Message(_) => "a message",
                        Heard::Unreadable { .. } => "does not read",
                    };
                    eprintln!("line {:<34} {kind}", heard.line());
                }
                match heard {
                    Heard::Reading(reading) => self.waiting.push_back(reading),
                    Heard::Message(_) => {}
                    Heard::Unreadable { line, why } => eprintln!("note: a line from the TD1S did not read, as {why}: {line:?}"),
                }
            }
        }
    }
}

/// Lines typed at the keyboard, as they are entered. When there is no
/// keyboard (input closed), none ever come.
pub fn typed_lines() -> Receiver<String> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { return };
            if send.send(line.trim().to_lowercase()).is_err() {
                return;
            }
        }
    });
    receive
}

/// A reading in words: `TD 3.7  #7a2938`, saying when its TD is at the
/// meter's ceiling.
pub fn words(reading: &Reading) -> String {
    let suspect = match reading.td_mm >= photogen_core::filament::METER_CEILING_MM {
        true => "  (the meter's ceiling: suspect)",
        false => "",
    };
    format!("TD {}  {}{suspect}", reading.td_mm, to_hex(reading.color))
}

pub fn run(args: &Td1sArgs) -> Result<()> {
    let mut listener = Listener::open(&args.meter)?;
    if !args.meter.raw && !args.meter.bytes {
        eprintln!("Push a filament through the meter; each reading is shown as it comes. Ctrl+C ends.");
    }
    loop {
        let reading = match listener.next() {
            Ok(reading) => reading,
            // A replayed file is listened to to its end.
            Err(_) if listener.replay && listener.ended => return Ok(()),
            Err(e) => return Err(e),
        };
        println!("{}  ({})", words(&reading), reading.line);
        if args.once {
            return Ok(());
        }
    }
}
