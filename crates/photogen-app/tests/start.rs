//! The desktop program itself, started as a user or a script starts it.
#![cfg(not(target_arch = "wasm32"))]

use std::process::Command;

const PROGRAM: &str = env!("CARGO_BIN_EXE_photogen-app");

#[test]
fn what_it_prints_reaches_whoever_started_it() {
    let output = Command::new(PROGRAM).arg("--version").output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), concat!("photogen-app ", env!("CARGO_PKG_VERSION")));
}

/// Windows opens a terminal beside any program not marked as having a
/// window: the "subsystem" of its header, 2 for a window and 3 for a terminal.
#[cfg(windows)]
#[test]
fn it_opens_no_terminal_of_its_own() {
    let program = std::fs::read(PROGRAM).unwrap();
    let header = u32::from_le_bytes(program[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&program[header..header + 4], b"PE\0\0");
    let subsystem = header + 24 + 68;
    assert_eq!(u16::from_le_bytes(program[subsystem..subsystem + 2].try_into().unwrap()), 2);
}
