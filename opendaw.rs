// rustc --edition 2024 -C opt-level=s -C lto -C panic=abort opendaw.rs
// ./opendaw < groove.od > groove.wav    (also reads Standard MIDI files)
// ./opendaw --score < song.mid > song.od
#![cfg_attr(not(test), no_std, no_main)]

use core::f64::consts::TAU;
mod manifold;
use manifold::{RATE, Sound, Timbre};

type Result<T> = core::result::Result<T, &'static str>;
const NOTES: usize = 8192;
const SOUNDS: usize = 32;
const TAIL: u32 = RATE / 10;

#[derive(Clone, Copy, Default)]
struct Note {
    start: u32, // absolute ticks
    end: u32,
    track: u16,
    channel: u8,
    key: u8,
    velocity: u8,
}

struct Project {
    ppq: u16,
    notes: [Note; NOTES],
    count: usize,
    tempos: [(u32, u32); 256], // tick, microseconds per quarter
    changes: usize,
    sounds: [Sound; SOUNDS],
    instruments: usize,
    end: u32,
}

impl Project {
    fn tempo(&mut self, tick: u32, us: u32) -> Result<()> {
        if us == 0 || us > 0xffffff || self.changes == self.tempos.len() {
            return Err("invalid tempo or too many tempo changes");
        }
        let i = self.tempos[..self.changes].partition_point(|t| t.0 <= tick);
        self.tempos.copy_within(i..self.changes, i + 1);
        self.tempos[i] = (tick, us);
        self.changes += 1;
        Ok(())
    }

    fn push(&mut self, note: Note) -> Result<()> {
        *self.notes.get_mut(self.count).ok_or("too many notes")? = note;
        self.count += 1;
        Ok(())
    }

    // Accumulate in tick-microseconds. Round only once, at the sample boundary.
    fn frame(&self, tick: u32) -> Result<u32> {
        let (mut last, mut us, mut sum) = (0, 500_000, 0u64);
        for &(at, next) in &self.tempos[..self.changes] {
            if at > tick { break; }
            sum += u64::from(at - last) * us;
            last = at;
            us = u64::from(next);
        }
        sum += u64::from(tick - last) * us;
        // Reduce 48,000 / 1,000,000 before multiplying, to fit in u64.
        let divisor = u64::from(self.ppq) * 125;
        let frames = (sum * u64::from(RATE / 8000) + divisor / 2) / divisor;
        frames.try_into().map_err(|_| "song too long")
    }

    fn load(data: &[u8]) -> Result<Self> {
        let mut song = Self {
            ppq: 0, notes: [Note::default(); NOTES], count: 0,
            tempos: [(0, 0); 256], changes: 0, end: 0,
            sounds: [Sound::default(); SOUNDS], instruments: 0,
        };
        if data.starts_with(b"MThd") { song.midi(data)?; } else { song.text(data)?; }
        if song.ppq == 0 || song.ppq > 32767 { return Err("expected metrical time"); }
        if song.count == 0 && song.instruments == 0 { return Err("no notes"); }
        for note in &song.notes[..song.count] {
            if note.end <= note.start || note.channel > 15 || note.key > 127
                || !(1..=127).contains(&note.velocity) {
                return Err("invalid or unfinished note");
            }
            song.end = song.end.max(note.end);
        }
        Ok(song)
    }

    fn save(&self, mut out: impl core::fmt::Write) -> core::fmt::Result {
        writeln!(out, "OD1 {}", self.ppq)?;
        for (at, us) in &self.tempos[..self.changes] {
            writeln!(out, "tempo {at} {us}")?;
        }
        for s in &self.sounds[..self.instruments] {
            writeln!(out, "sound {} {} {} {} {} {} {}",
                s.track, s.x, s.y, s.level, s.pan, s.tone, s.decay)?;
        }
        for n in &self.notes[..self.count] {
            writeln!(out, "{} {} {} {} {} {}", n.start, n.end - n.start,
                n.track, n.channel, n.key, n.velocity)?;
        }
        writeln!(out, "end {}", self.end)
    }

    fn text(&mut self, data: &[u8]) -> Result<()> {
        const BAD: &str = "invalid OD1 score";
        fn number<T: core::str::FromStr>(s: &str) -> Result<T> {
            s.parse().map_err(|_| BAD)
        }

        let lines = core::str::from_utf8(data).map_err(|_| BAD)?.lines();
        let mut rows = lines.map(|s| s.split('#').next().unwrap_or("").trim_ascii())
            .filter(|s| !s.is_empty());
        let header = rows.next().and_then(|s| s.strip_prefix("OD1 ")).ok_or(BAD)?;
        self.ppq = number(header.trim_ascii())?;
        for row in rows {
            let mut fields = row.split_ascii_whitespace();
            let first = fields.next().ok_or(BAD)?;
            let mut next = || fields.next().ok_or(BAD);
            if first == "tempo" {
                self.tempo(number(next()?)?, number(next()?)?)?;
            } else if first == "sound" {
                let s = Sound {
                    track: number(next()?)?, x: number(next()?)?, y: number(next()?)?,
                    level: number(next()?)?, pan: number(next()?)?,
                    tone: number(next()?)?, decay: number(next()?)?,
                };
                if !s.valid() || self.sounds[..self.instruments].iter().any(|v| v.track == s.track) {
                    return Err("invalid or duplicate track sound");
                }
                *self.sounds.get_mut(self.instruments).ok_or("too many sounds")? = s;
                self.instruments += 1;
            } else if first == "end" {
                self.end = number(next()?)?;
            } else {
                let start: u32 = number(first)?;
                self.push(Note {
                    start,
                    end: start.checked_add(number(next()?)?).ok_or(BAD)?,
                    track: number(next()?)?,
                    channel: number(next()?)?,
                    key: number(next()?)?,
                    velocity: number(next()?)?,
                })?;
            }
            if fields.next().is_some() { return Err(BAD); }
        }
        Ok(())
    }
}

const BAD_MIDI: &str = "invalid MIDI file";
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n).ok_or(BAD_MIDI)?;
        self.0 = rest;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8> { Ok(self.take(1)?[0]) }

    fn word(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes([self.byte()?, self.byte()?]))
    }

    fn chunk(&mut self, id: &[u8]) -> Result<Reader<'a>> {
        if self.take(4)? != id { return Err(BAD_MIDI); }
        let len = (usize::from(self.word()?) << 16) | usize::from(self.word()?);
        Ok(Reader(self.take(len)?))
    }

    fn variable(&mut self) -> Result<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let b = self.byte()?;
            value = value * 128 + u32::from(b & 127);
            if b < 128 { return Ok(value); }
        }
        Err(BAD_MIDI)
    }
}

impl Project {
    fn midi(&mut self, bytes: &[u8]) -> Result<()> {
        let mut file = Reader(bytes);
        let mut header = file.chunk(b"MThd")?;
        let format = header.word()?;
        let tracks = header.word()?;
        self.ppq = header.word()?;
        if format > 1 || (format == 0 && tracks != 1) {
            return Err("expected MIDI format 0 or 1");
        }
        for track in 0..tracks {
            let mut r = file.chunk(b"MTrk")?;
            let (mut tick, mut status) = (0u32, 0u8);
            let first = self.count;
            loop {
                tick = tick.checked_add(r.variable()?).ok_or(BAD_MIDI)?;
                let b = r.byte()?;
                if matches!(b, 0xff | 0xf0 | 0xf7) {
                    status = 0;
                    let tag = if b == 0xff { r.byte()? } else { 0 };
                    let len = r.variable()?;
                    let payload = r.take(len as usize)?;
                    match (tag, payload) {
                        (0x2f, []) if r.0.is_empty() => { self.end = self.end.max(tick); break; }
                        (0x51, &[a, b, c]) => self.tempo(tick, u32::from_be_bytes([0, a, b, c]))?,
                        (0x2f | 0x51, _) => return Err(BAD_MIDI),
                        _ => {}
                    }
                    continue;
                }
                // Running status lets consecutive events share the previous status byte.
                let key = if b < 128 { b } else { status = b; r.byte()? };
                let kind = status >> 4;
                let channel = status & 15;
                let value = if matches!(kind, 12 | 13) { 0 } else { r.byte()? };
                if !(8..=14).contains(&kind) || key > 127 || value > 127 { return Err(BAD_MIDI); }
                if kind == 9 && value != 0 {
                    self.push(Note { start: tick, end: 0, track, channel, key, velocity: value })?;
                } else if kind == 8 || kind == 9 {
                    if let Some(note) = self.notes[first..self.count].iter_mut().rev()
                        .find(|n| n.end == 0 && n.channel == channel && n.key == key) {
                        if note.start == tick { return Err("zero length MIDI note"); }
                        note.end = tick;
                    }
                }
            }
        }
        if !file.0.is_empty() { return Err(BAD_MIDI); }
        Ok(())
    }
}

#[cfg_attr(target_os = "linux", link(name = "m"))]
unsafe extern "C" {
    fn sin(x: f64) -> f64;
    fn exp2(x: f64) -> f64;
}

#[derive(Default, Copy, Clone)]
struct Voice {
    start: u32,
    stop: u32,
    phase_step: f64,
    gain: f64,
    instrument: Option<u8>,
}

impl Voice {
    // Keep the fundamental centered. Move only the upper partials.
    fn mix(&self, offset: u32, block: &mut [[f64; 2]]) {
        let end = (self.stop + TAIL).min(offset + block.len() as u32);
        for frame in self.start.max(offset)..end {
            let age = (frame - self.start) as f64;
            let attack = (age / (RATE as f64 * 0.003)).min(1.0);
            let release = (self.stop + TAIL - frame).min(TAIL) as f64 / TAIL as f64;
            let env = self.gain * attack * release * release;
            let wave = unsafe { sin(age * self.phase_step) };
            let mut upper = 0.0;
            if self.phase_step < TAU / 4.0 {
                upper = 0.26 * unsafe { sin(2.0 * age * self.phase_step) };
            }
            if self.phase_step < TAU / 6.0 {
                upper += 0.10 * wave * (3.0 - 4.0 * wave * wave);
            }
            let pan = unsafe { sin(TAU * 0.23 * frame as f64 / RATE as f64) };
            let stereo = &mut block[(frame - offset) as usize];
            stereo[0] += env * (wave + upper * (0.5 - 0.5 * pan));
            stereo[1] += env * (wave + upper * (0.5 + 0.5 * pan));
        }
    }
}

// Float WAV preserves headroom for subsequent mixing. Each block is independent.
fn render(song: &Project, mut write: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
    let timbres = song.sounds.map(Timbre::new);
    let mut frames = song.frame(song.end)?;
    if song.instruments == 0 { frames = frames.checked_add(TAIL).ok_or("song too long")?; }
    let mut voices = [Voice::default(); NOTES];
    for (voice, n) in voices.iter_mut().zip(&song.notes[..song.count]) {
        let ratio = unsafe { exp2((n.key as f64 - 69.0) / 12.0) };
        let instrument = song.sounds[..song.instruments].iter().position(|s| s.track == n.track);
        *voice = Voice {
            start: song.frame(n.start)?,
            stop: song.frame(n.end)?,
            phase_step: TAU * 440.0 * ratio / RATE as f64,
            gain: 0.27 * n.velocity as f64 / 127.0,
            instrument: instrument.map(|i| i as u8),
        };
        let tail = instrument.map_or(TAIL, |i| timbres[i].tail());
        frames = frames.max(voice.stop.checked_add(tail).ok_or("song too long")?);
    }
    let bytes = frames.checked_mul(8).filter(|&n| n <= u32::MAX - 50).ok_or("WAV too large")?;

    write(b"RIFF")?;
    write(&(bytes + 50).to_le_bytes())?;
    write(b"WAVEfmt \x12\0\0\0\x03\0\x02\0")?;
    write(&RATE.to_le_bytes())?;
    write(&(RATE * 8).to_le_bytes())?;
    write(b"\x08\0\x20\0\0\0fact\x04\0\0\0")?;
    write(&frames.to_le_bytes())?;
    write(b"data")?;
    write(&bytes.to_le_bytes())?;

    const BLOCK: usize = 1024;
    for offset in (0..frames).step_by(BLOCK) {
        let len = BLOCK.min((frames - offset) as usize);
        let mut mix = [[0.0; 2]; BLOCK];
        for (voice, n) in voices[..song.count].iter().zip(&song.notes) {
            if let Some(i) = voice.instrument {
                let timbre = &timbres[i as usize];
                let start = offset.max(voice.start);
                let end = (offset + len as u32).min(voice.stop + timbre.tail());
                if start < end {
                    timbre.mix(&mut mix[(start-offset) as usize..(end-offset) as usize],
                        start - voice.start, voice.stop - voice.start, n.key, n.velocity);
                }
            } else {
                voice.mix(offset, &mut mix[..len]);
            }
        }
        let mut pcm = [0u8; BLOCK * 8];
        for (dst, &sample) in pcm.chunks_exact_mut(4).zip(mix[..len].iter().flatten()) {
            dst.copy_from_slice(&(sample as f32).to_le_bytes());
        }
        write(&pcm[..len * 8])?;
    }
    Ok(())
}

#[cfg(not(test))]
mod cli {
    use super::*;
    use core::ffi::{c_char, CStr};
    const USAGE: &str = "usage: ./opendaw [--score] < input.mid-or-od > output.wav-or-od";

    #[link(name = "c")]
    unsafe extern "C" {
        fn read(fd: i32, buf: *mut u8, len: usize) -> isize;
        fn write(fd: i32, buf: *const u8, len: usize) -> isize;
        fn isatty(fd: i32) -> i32;
        fn abort() -> !;
    }

    #[panic_handler]
    fn panic(_: &core::panic::PanicInfo) -> ! { unsafe { abort() } }

    fn send(fd: i32, mut bytes: &[u8]) -> Result<()> {
        while !bytes.is_empty() {
            let n = unsafe { write(fd, bytes.as_ptr(), bytes.len()) };
            if n <= 0 { return Err("write failed"); }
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
            if n < 0 { return Err("read failed"); }
            if n == 0 { break; }
            used += n as usize;
            if used == input.len() { return Err("input exceeds 384 KiB"); }
        }
        let song = Project::load(&input[..used])?;
        if score {
            song.save(Stdout).map_err(|_| "write failed")
        } else {
            render(&song, |bytes| send(1, bytes))
        }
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
}

#[cfg(test)]
mod tests {
    use super::*;

    // Conductor track slows to 60 BPM halfway through an A4. Running status at note-off.
    const MIDI: &[u8] = b"MThd\0\0\0\x06\0\x01\0\x02\x01\xe0\
        MTrk\0\0\0\x0c\x83\x60\xff\x51\x03\x0f\x42\x40\0\xff\x2f\0\
        MTrk\0\0\0\x0c\0\x92\x45\x64\x87\x40\x45\0\0\xff\x2f\0";

    fn wav(song: &Project) -> Vec<u8> {
        let mut bytes = Vec::new();
        render(song, |b| { bytes.extend_from_slice(b); Ok(()) }).unwrap();
        bytes
    }

    #[test]
    fn midi_and_text_share_timing_and_sound() {
        let song = Project::load(MIDI).unwrap();
        assert_eq!(song.frame(480), Ok(24_000));
        assert_eq!(song.frame(960), Ok(72_000));
        let mut score = String::new();
        song.save(&mut score).unwrap();
        assert_eq!(score, "OD1 480\ntempo 480 1000000\n0 960 1 2 69 100\nend 960\n");
        assert_eq!(wav(&song), wav(&Project::load(score.as_bytes()).unwrap()));
    }

    #[test]
    fn channels_have_independent_note_lengths() {
        let song = Project::load(b"MThd\0\0\0\x06\0\0\0\x01\0\x60\
            MTrk\0\0\0\x14\0\x90\x3c\x64\0\x91\x3c\x64\
            \x30\x80\x3c\0\x30\x81\x3c\0\x60\xff\x2f\0").unwrap();
        assert_eq!((song.notes[0].end, song.notes[1].end, song.end), (48, 96, 192));
    }

    #[test]
    fn demo_has_stereo_signal_and_headroom() {
        let data = wav(&Project::load(include_bytes!("groove.od")).unwrap());
        assert_eq!(&data[..4], b"RIFF");
        assert_eq!(data.len(), 58 + 184_800 * 8);
        let mut stereo = false;
        for frame in data[58..].chunks_exact(8) {
            stereo |= frame[..4] != frame[4..];
            for sample in frame.chunks_exact(4) {
                assert!(f32::from_le_bytes(sample.try_into().unwrap()).abs() < 1.0);
            }
        }
        assert!(stereo);
    }

    #[test]
    fn studio_score_retains_the_mix() {
        let song = Project::load(include_bytes!("after-hours.od")).unwrap();
        assert_eq!((song.instruments, song.count), (5, 36));
        let mut text = String::new();
        song.save(&mut text).unwrap();
        let copy = Project::load(text.as_bytes()).unwrap();
        assert_eq!(song.sounds, copy.sounds);
        let data = wav(&song);
        assert_eq!(data, wav(&copy));
        let mut peak = 0.0f32;
        for sample in data[58..].chunks_exact(4) {
            let value = f32::from_le_bytes(sample.try_into().unwrap());
            assert!(value.is_finite());
            peak = peak.max(value.abs());
        }
        assert!((0.2..1.0).contains(&peak));
    }

    #[test]
    fn malformed_sounds_are_rejected() {
        assert!(Project::load(b"OD1 960\nsound 0 1200 0 50 0 50 50").is_err());
        assert!(Project::load(b"OD1 960\nsound 0 0 0 50 -101 50 50").is_err());
        assert!(Project::load(b"OD1 960\nsound 1 0 0 50 0 50 50\nsound 1 0 0 50 0 50 50").is_err());
    }

    #[test]
    fn malformed_or_oversized_inputs_fail_before_audio() {
        for len in 0..MIDI.len() { assert!(Project::load(&MIDI[..len]).is_err()); }
        assert!(Project::load(b"OD1 0\n0 10 0 0 69 80").is_err());
        assert!(Project::load(b"OD1 96\n4294967295 1 0 0 69 80").is_err());
        let song = Project::load(b"OD1 96\n0 4294967295 0 0 69 80").unwrap();
        assert!(render(&song, |_| panic!("unexpected output")).is_err());
    }
}
