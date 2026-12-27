//! A flat performance from OD1 text or MIDI. Timing here can be finer than the desktop grid.
#[cfg(any(desktop, test))]
use super::{BANK, Hit, Song};
use super::{Result, manifold::Sound};
#[cfg(any(not(desktop), test))]
use super::{
    manifold::{RATE, Timbre},
    wav::write_wav,
};
#[cfg(any(not(desktop), test))]
use core::f64::consts::TAU;

const NOTES: usize = 8192;
const SOUNDS: usize = 32;
#[cfg(any(not(desktop), test))]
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

pub struct Score {
    ppq: u16,
    notes: [Note; NOTES],
    count: usize,
    tempos: [(u32, u32); 256], // tick, microseconds per quarter
    changes: usize,
    sounds: [Sound; SOUNDS],
    instruments: usize,
    end: u32,
}

impl Score {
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
    #[cfg(any(not(desktop), test))]
    fn frame(&self, tick: u32) -> Result<u32> {
        let (mut last, mut us, mut sum) = (0, 500_000, 0u64);
        for &(at, next) in &self.tempos[..self.changes] {
            if at > tick {
                break;
            }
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

    pub fn load(data: &[u8]) -> Result<Self> {
        let mut song = Self {
            ppq: 0,
            notes: [Note::default(); NOTES],
            count: 0,
            tempos: [(0, 0); 256],
            changes: 0,
            end: 0,
            sounds: [Sound::default(); SOUNDS],
            instruments: 0,
        };
        if data.starts_with(b"MThd") {
            song.midi(data)?;
        } else {
            song.text(data)?;
        }
        if song.ppq == 0 || song.ppq > 32767 {
            return Err("expected metrical time");
        }
        if song.count == 0 && song.instruments == 0 {
            return Err("no notes");
        }
        for note in &song.notes[..song.count] {
            if note.end <= note.start
                || note.channel > 15
                || note.key > 127
                || !(1..=127).contains(&note.velocity)
            {
                return Err("invalid or unfinished note");
            }
            song.end = song.end.max(note.end);
        }
        Ok(song)
    }

    #[cfg(any(not(desktop), test))]
    pub fn save(&self, mut out: impl core::fmt::Write) -> core::fmt::Result {
        writeln!(out, "OD1 {}", self.ppq)?;
        for (at, us) in &self.tempos[..self.changes] {
            writeln!(out, "tempo {at} {us}")?;
        }
        for s in &self.sounds[..self.instruments] {
            writeln!(out, "sound {} {} {} {} {} {} {}", s.track, s.x, s.y, s.level, s.pan, s.tone, s.decay)?;
        }
        for n in &self.notes[..self.count] {
            writeln!(
                out,
                "{} {} {} {} {} {}",
                n.start,
                n.end - n.start,
                n.track,
                n.channel,
                n.key,
                n.velocity
            )?;
        }
        writeln!(out, "end {}", self.end)
    }

    fn text(&mut self, data: &[u8]) -> Result<()> {
        const BAD: &str = "invalid OD1 score";
        fn number<T: core::str::FromStr>(s: &str) -> Result<T> {
            s.parse().map_err(|_| BAD)
        }

        let lines = core::str::from_utf8(data).map_err(|_| BAD)?.lines();
        let mut rows =
            lines.map(|s| s.split('#').next().unwrap_or("").trim_ascii()).filter(|s| !s.is_empty());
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
                    track: number(next()?)?,
                    x: number(next()?)?,
                    y: number(next()?)?,
                    level: number(next()?)?,
                    pan: number(next()?)?,
                    tone: number(next()?)?,
                    decay: number(next()?)?,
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
            if fields.next().is_some() {
                return Err(BAD);
            }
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

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn word(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes([self.byte()?, self.byte()?]))
    }

    fn chunk(&mut self, id: &[u8]) -> Result<Reader<'a>> {
        if self.take(4)? != id {
            return Err(BAD_MIDI);
        }
        let len = (usize::from(self.word()?) << 16) | usize::from(self.word()?);
        Ok(Reader(self.take(len)?))
    }

    fn variable(&mut self) -> Result<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let b = self.byte()?;
            value = value * 128 + u32::from(b & 127);
            if b < 128 {
                return Ok(value);
            }
        }
        Err(BAD_MIDI)
    }
}

impl Score {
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
                        (0x2f, []) if r.0.is_empty() => {
                            self.end = self.end.max(tick);
                            break;
                        }
                        (0x51, &[a, b, c]) => self.tempo(tick, u32::from_be_bytes([0, a, b, c]))?,
                        (0x2f | 0x51, _) => return Err(BAD_MIDI),
                        _ => {}
                    }
                    continue;
                }
                // Running status lets consecutive events share the previous status byte.
                let key = if b < 128 {
                    b
                } else {
                    status = b;
                    r.byte()?
                };
                let kind = status >> 4;
                let channel = status & 15;
                let value = if matches!(kind, 12 | 13) { 0 } else { r.byte()? };
                if !(8..=14).contains(&kind) || key > 127 || value > 127 {
                    return Err(BAD_MIDI);
                }
                if kind == 9 && value != 0 {
                    self.push(Note { start: tick, end: 0, track, channel, key, velocity: value })?;
                } else if kind == 8 || kind == 9 {
                    if let Some(note) = self.notes[first..self.count]
                        .iter_mut()
                        .rev()
                        .find(|n| n.end == 0 && n.channel == channel && n.key == key)
                    {
                        if note.start == tick {
                            return Err("zero length MIDI note");
                        }
                        note.end = tick;
                    }
                }
            }
        }
        if !file.0.is_empty() {
            return Err(BAD_MIDI);
        }
        Ok(())
    }
}

// The bundled demo is a single bar of sixteenth notes at 960 ticks per beat.
// An empty project keeps its instrument setup.
#[cfg(any(desktop, test))]
impl Song {
    pub fn initial(demo: bool) -> Self {
        let p = Score::load(include_bytes!("../../examples/after-hours.od")).unwrap();
        let mut s = Self::empty();
        s.count = p.instruments as u8;
        for (i, t) in s.tracks.iter_mut().take(super::song::LEGACY_TRACKS).enumerate() {
            t.sound = if i < p.instruments {
                s.clips[i][0] = (i * BANK) as u8;
                p.sounds[i]
            } else {
                let (x, y) = super::manifold::CENTERS[i - p.instruments];
                Sound { track: i as u16, x, y, level: 55, pan: 0, tone: 50, decay: 50 }
            };
            t.layer = Sound { x: 145, y: 208, level: 0, ..t.sound };
        }
        if demo {
            for n in &p.notes[..p.count] {
                let lane = &mut s.patterns[n.track as usize * BANK];
                *lane.iter_mut().find(|h| h.len == 0).unwrap() = Hit {
                    step: (n.start / 240) as u8,
                    len: ((n.end - n.start) / 240) as u8,
                    key: n.key,
                    velocity: n.velocity,
                    ..Hit::default()
                };
            }
        }
        s
    }
}

#[cfg(any(not(desktop), test))]
#[cfg_attr(target_os = "linux", link(name = "m"))]
#[cfg_attr(windows, link(name = "ucrtbase", kind = "raw-dylib"))]
unsafe extern "C" {
    fn sin(x: f64) -> f64;
    fn exp2(x: f64) -> f64;
}

#[cfg(any(not(desktop), test))]
#[derive(Default, Copy, Clone)]
struct Voice {
    start: u32,
    stop: u32,
    phase_step: f64,
    gain: f64,
    instrument: Option<u8>,
    #[cfg(room)]
    step: u8,
}

#[cfg(any(not(desktop), test))]
impl Voice {
    fn pitched(&self, note: &Note, timbre: &Timbre, offset: u32, mix: &mut [[f64; 2]]) {
        let start = offset.max(self.start);
        let end = (offset + mix.len() as u32).min(self.stop + timbre.tail());
        if start < end {
            timbre.play(
                &mut mix[(start - offset) as usize..(end - offset) as usize],
                start - self.start,
                self.stop - self.start,
                note.key,
                note.velocity,
                super::manifold::Articulation {
                    #[cfg(room)]
                    step: self.step,
                    ..Default::default()
                },
            );
        }
    }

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
#[cfg(any(not(desktop), test))]
pub fn render(song: &Score, mut write: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
    let timbres = song.sounds.map(Timbre::new);
    #[cfg(alloy)]
    use super::{manifold::strings::HISTORY, plan::shifted};
    #[cfg(alloy)]
    let buses = timbres.map(|t| t.amp(None));
    let mut frames = song.frame(song.end)?;
    if song.instruments == 0 {
        frames = frames.checked_add(TAIL).ok_or("song too long")?;
    }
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
            #[cfg(room)]
            step: (n.start as u64 * 4 / song.ppq as u64 % 16) as u8,
        };
        let tail = instrument.map_or(TAIL, |i| timbres[i].tail());
        #[cfg(alloy)]
        let tail = tail + if instrument.is_some_and(|i| buses[i].is_some()) { HISTORY as u32 } else { 0 };
        frames = frames.max(voice.stop.checked_add(tail).ok_or("song too long")?);
    }
    write_wav(frames, &mut write, |offset, mix| {
        // Chord tones must reach a shared amp together even in a flat score.
        #[cfg(alloy)]
        for (i, bus) in buses[..song.instruments].iter().enumerate() {
            let Some(amp) = bus else { continue };
            amp.render(mix, |shift, input| {
                let (at, buf) = shifted(offset, shift as i32 - HISTORY as i32, input);
                for (voice, n) in voices[..song.count].iter().zip(&song.notes) {
                    if voice.instrument == Some(i as u8) {
                        voice.pitched(n, &timbres[i], at, buf);
                    }
                }
            });
        }
        for (voice, n) in voices[..song.count].iter().zip(&song.notes) {
            if let Some(i) = voice.instrument {
                #[cfg(alloy)]
                if buses[i as usize].is_some() {
                    continue;
                }
                voice.pitched(n, &timbres[i as usize], offset, mix);
            } else {
                voice.mix(offset, mix);
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Conductor track slows to 60 BPM halfway through an A4. Running status at note-off.
    const MIDI: &[u8] = b"MThd\0\0\0\x06\0\x01\0\x02\x01\xe0\
        MTrk\0\0\0\x0c\x83\x60\xff\x51\x03\x0f\x42\x40\0\xff\x2f\0\
        MTrk\0\0\0\x0c\0\x92\x45\x64\x87\x40\x45\0\0\xff\x2f\0";

    fn wav(song: &Score) -> Vec<u8> {
        let mut bytes = Vec::new();
        render(song, |b| {
            bytes.extend_from_slice(b);
            Ok(())
        })
        .unwrap();
        bytes
    }

    #[test]
    fn midi_and_text_share_timing_and_sound() {
        let song = Score::load(MIDI).unwrap();
        assert_eq!(song.frame(480), Ok(24_000));
        assert_eq!(song.frame(960), Ok(72_000));
        let mut score = String::new();
        song.save(&mut score).unwrap();
        assert_eq!(score, "OD1 480\ntempo 480 1000000\n0 960 1 2 69 100\nend 960\n");
        assert_eq!(wav(&song), wav(&Score::load(score.as_bytes()).unwrap()));
    }

    #[test]
    fn channels_have_independent_note_lengths() {
        let song = Score::load(
            b"MThd\0\0\0\x06\0\0\0\x01\0\x60\
            MTrk\0\0\0\x14\0\x90\x3c\x64\0\x91\x3c\x64\
            \x30\x80\x3c\0\x30\x81\x3c\0\x60\xff\x2f\0",
        )
        .unwrap();
        assert_eq!((song.notes[0].end, song.notes[1].end, song.end), (48, 96, 192));
    }

    #[test]
    fn demo_has_stereo_signal_and_headroom() {
        let data = wav(&Score::load(include_bytes!("../../examples/groove.od")).unwrap());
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
    fn od1_round_trip_retains_the_mix() {
        let song = Score::load(include_bytes!("../../examples/after-hours.od")).unwrap();
        assert_eq!((song.instruments, song.count), (5, 36));
        let mut text = String::new();
        song.save(&mut text).unwrap();
        let copy = Score::load(text.as_bytes()).unwrap();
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
        assert!(Score::load(b"OD1 960\nsound 0 1200 0 50 0 50 50").is_err());
        assert!(Score::load(b"OD1 960\nsound 0 0 0 50 -101 50 50").is_err());
        assert!(Score::load(b"OD1 960\nsound 1 0 0 50 0 50 50\nsound 1 0 0 50 0 50 50").is_err());
    }

    #[test]
    fn malformed_or_oversized_inputs_fail_before_audio() {
        for len in 0..MIDI.len() {
            assert!(Score::load(&MIDI[..len]).is_err());
        }
        assert!(Score::load(b"OD1 0\n0 10 0 0 69 80").is_err());
        assert!(Score::load(b"OD1 96\n4294967295 1 0 0 69 80").is_err());
        let song = Score::load(b"OD1 96\n0 4294967295 0 0 69 80").unwrap();
        assert!(render(&song, |_| panic!("unexpected output")).is_err());
    }
}
