//! `photogen td1s`, and the meter as `photogen library read` reads it: a
//! BIQU AJAX TD1S found by its USB ids, or a port named, or a file of what
//! a meter once sent.

use std::collections::VecDeque;
use std::io::Read;
use std::path::PathBuf;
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
    /// Show everything received from the meter, as it comes, on the error
    /// stream: for finding out what it sends
    #[arg(long)]
    pub raw: bool,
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

/// The meter being listened to, with readings heard but not yet taken.
pub struct Listener {
    meter: Meter<Box<dyn Read + Send>>,
    waiting: VecDeque<Reading>,
    raw: bool,
    timeout: Option<Duration>,
    replay: bool,
}

impl Listener {
    /// Opens the meter the arguments name, saying where on the error stream.
    pub fn open(args: &MeterArgs) -> Result<Self> {
        let timeout = args.timeout.map(Duration::from_secs_f64);
        let listener = |meter, replay| Self { meter, waiting: VecDeque::new(), raw: args.raw, timeout, replay };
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
        if args.raw || args.port.is_none() {
            eprintln!("Serial ports here: {}", found.ports_in_words());
        }
        if let (None, Some(note)) = (&args.port, &found.note) {
            eprintln!("note: {note}");
        }
        let meter = photogen_td1s::serial::open(&port).with_context(|| format!("opening {port}"))?;
        eprintln!("Listening to the TD1S on {port} ({how}), with DTR and RTS raised");
        Ok(listener(meter, false))
    }

    /// The next reading, waiting at most the timeout from now. Lines that
    /// look like readings but do not read are told on the error stream.
    pub fn next(&mut self) -> Result<Reading> {
        let started = Instant::now();
        loop {
            if let Some(reading) = self.waiting.pop_front() {
                return Ok(reading);
            }
            if let Some(timeout) = self.timeout
                && started.elapsed() >= timeout
            {
                let pending = self.meter.pending();
                let unfinished = match pending.is_empty() {
                    true => String::new(),
                    false => format!("; {} received with no line ending yet", shown(pending)),
                };
                bail!("no reading from the TD1S in {:.0} s{unfinished}. Run `photogen td1s --raw` to see what it sends", timeout.as_secs_f64());
            }
            let Some(received) = self.meter.receive().context("reading the TD1S")? else {
                match self.replay {
                    true => bail!("the replayed file holds no more readings"),
                    false => bail!("the TD1S's port closed: was it unplugged?"),
                }
            };
            if self.raw && !received.bytes.is_empty() {
                eprintln!("received {}", shown(&received.bytes));
            }
            for heard in received.heard {
                match heard {
                    Heard::Reading(reading) => self.waiting.push_back(reading),
                    Heard::Message(text) if self.raw => eprintln!("  a message, not a reading: {text:?}"),
                    Heard::Message(_) => {}
                    Heard::Unreadable { line, why } => eprintln!("note: a line from the TD1S did not read, as {why}: {line:?}"),
                }
            }
        }
    }
}

/// A reading in words: `TD 3.7  #7a2938`.
pub fn words(reading: &Reading) -> String {
    format!("TD {}  {}", reading.td_mm, to_hex(reading.color))
}

pub fn run(args: &Td1sArgs) -> Result<()> {
    let mut listener = Listener::open(&args.meter)?;
    if !args.meter.raw {
        eprintln!("Push a filament through the meter; each reading is shown as it comes. Ctrl+C ends.");
    }
    loop {
        let reading = listener.next()?;
        println!("{}  ({})", words(&reading), reading.line);
        if args.once {
            return Ok(());
        }
    }
}
