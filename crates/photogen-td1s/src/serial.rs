//! The meter's serial port: finding it among the system's ports by its USB
//! ids, and opening it to read. Ports are only listed, never opened, to
//! find the meter: Bluetooth links appear as serial ports too, and opening
//! one can hang for seconds.

use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serialport::SerialPortType;

use crate::{BAUD_RATE, Found, Meter, Port};

/// How long one read waits before it returns empty-handed, so that whoever
/// reads can stop or give up in good time.
pub const READ_WAIT: Duration = Duration::from_millis(250);

/// The serial ports on this machine, as the system lists them.
pub fn ports() -> std::io::Result<Vec<Port>> {
    let listed = serialport::available_ports().map_err(std::io::Error::other)?;
    let mut ports: Vec<Port> = listed
        .into_iter()
        .map(|p| {
            let (usb, kind) = match p.port_type {
                SerialPortType::UsbPort(usb) => (Some((usb.vid, usb.pid)), "USB"),
                SerialPortType::BluetoothPort => (None, "Bluetooth"),
                SerialPortType::PciPort => (None, "PCI"),
                SerialPortType::Unknown => (None, "unknown"),
            };
            Port { name: p.port_name, usb, kind: kind.into() }
        })
        .collect();
    ports.sort_by_key(|p| crate::port_order(&p.name));
    Ok(ports)
}

/// Looks for the meter among the ports listed, by its USB ids.
pub fn find() -> Found {
    match ports() {
        Ok(ports) => Found::among(ports),
        Err(e) => Found { port: None, ports: Vec::new(), note: Some(format!("the serial ports could not be listed: {e}")) },
    }
}

/// Opens the meter's port at its speed, with DTR and RTS raised, as many
/// USB serial devices send only while the computer holds DTR up. Each read
/// waits at most [`READ_WAIT`].
pub fn open(port: &str) -> std::io::Result<Meter<Box<dyn Read + Send>>> {
    let mut serial = serialport::new(port, BAUD_RATE).timeout(READ_WAIT).open().map_err(std::io::Error::other)?;
    serial.write_data_terminal_ready(true).map_err(std::io::Error::other)?;
    serial.write_request_to_send(true).map_err(std::io::Error::other)?;
    Ok(Meter::new(Box::new(serial)))
}

/// Now, as RFC 3339 in UTC, for stamping a reading.
pub fn now() -> String {
    crate::timestamp(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}
