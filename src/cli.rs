//! Command-line rendering and MIDI to OD1 conversion.
use crate::engine::{
    Plan, Result, Song,
    score::{Score, render},
};
use core::ffi::{CStr, c_char};
const USAGE: &str = "usage: ./opendaw [--score] < input.mid-od-or-odaw > output.wav-or-od";

#[link(name = "c")]
unsafe extern "C" {
    fn read(fd: i32, buf: *mut u8, len: usize) -> isize;
    fn write(fd: i32, buf: *const u8, len: usize) -> isize;
    fn isatty(fd: i32) -> i32;
    fn abort() -> !;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { abort() }
}

fn send(fd: i32, mut bytes: &[u8]) -> Result<()> {
    while !bytes.is_empty() {
        let n = unsafe { write(fd, bytes.as_ptr(), bytes.len()) };
        if n <= 0 {
            return Err("write failed");
        }
        bytes = &bytes[n as usize..];
    }
    Ok(())
}

struct Stdout;
impl core::fmt::Write for Stdout {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        send(1, s.as_bytes()).map_err(|_| core::fmt::Error)
    }
}

fn run(score: bool) -> Result<()> {
    if unsafe { isatty(0) != 0 || (!score && isatty(1) != 0) } {
        return Err(USAGE);
    }
    // Allow enough room to read back a full score with decimal fields.
    let mut input = [0u8; 384 * 1024 + 1];
    let mut used = 0;
    loop {
        let buf = &mut input[used..];
        let n = unsafe { read(0, buf.as_mut_ptr(), buf.len()) };
        if n < 0 {
            return Err("read failed");
        }
        if n == 0 {
            break;
        }
        used += n as usize;
        if used == input.len() {
            return Err("input exceeds 384 KiB");
        }
    }
    if input[..used].starts_with(b"ODAW") {
        if score {
            return Err("OD1 cannot preserve linked patterns and instruments");
        }
        let song = Song::decode(&input[..used])?;
        return Plan::compile(&song).export(|bytes| send(1, bytes));
    }
    let song = Score::load(&input[..used])?;
    if score { song.save(Stdout).map_err(|_| "write failed") } else { render(&song, |bytes| send(1, bytes)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn main(argc: i32, argv: *const *const c_char) -> i32 {
    let result = match argc {
        1 => run(false),
        2 if unsafe { CStr::from_ptr(*argv.add(1)) } == c"--score" => run(true),
        _ => Err(USAGE),
    };
    if let Err(msg) = result {
        let _ = send(2, msg.as_bytes());
        let _ = send(2, b"\n");
        return 1;
    }
    0
}
