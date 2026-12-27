//! Editable musical values and the versioned .odaw file format.
use super::{Result, manifold::Sound};

pub const TRACKS: usize = 18;
pub(super) const LEGACY_TRACKS: usize = 8;
pub const BARS: usize = 128;
pub const BANK: usize = 8;
pub const EMPTY: u8 = 255;
pub const STEPS: usize = 16;
pub const POLY: usize = 96;
pub type Pattern = [Hit; POLY];
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Hit {
    pub step: u8,
    pub len: u8, // Zero means a vacant slot. A pattern still occupies a full bar.
    pub key: u8,
    pub velocity: u8,
    pub slide: i8,   // Destination pitch relative to the key, in semitones.
    pub repeats: u8, // Additional attacks evenly spaced inside this note.
}
#[derive(Clone, Copy, Default, Debug, PartialEq)]
#[repr(C)]
pub struct Track {
    pub sound: Sound,
    pub layer: Sound,
    pub interval: i8,
    pub mute: bool,
    pub solo: bool,
    pub vacant: bool, // Unassigned slot below the highest occupied track.
    pub sub: u8,      // Main voice blend toward a centered sub oscillator.
    pub duck: u8,     // One-based trigger track, or zero for no ducking.
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Song {
    pub bpm: u16,
    pub bars: u8,
    pub count: u8, // One past the last occupied slot.
    pub tracks: [Track; TRACKS],
    pub patterns: [Pattern; TRACKS * BANK],
    pub clips: [[u8; BARS]; TRACKS],
}

impl Song {
    pub(super) fn empty() -> Self {
        Self {
            bpm: 112,
            bars: 1,
            count: 1,
            tracks: core::array::from_fn(|i| {
                let sound = Sound { track: i as u16, x: 404, y: 473, level: 55, tone: 50, decay: 50, pan: 0 };
                Track { sound, layer: Sound { x: 145, y: 208, level: 0, ..sound }, ..Track::default() }
            }),
            patterns: [[Hit::default(); POLY]; TRACKS * BANK],
            clips: [[EMPTY; BARS]; TRACKS],
        }
    }
    pub fn active(&self, index: usize) -> bool {
        index < self.count as usize && !self.tracks[index].vacant
    }
    pub(super) fn valid(&self) -> bool {
        if !(40..=240).contains(&self.bpm)
            || !(1..=BARS as u8).contains(&self.bars)
            || !(1..=TRACKS as u8).contains(&self.count)
            || self.tracks[self.count as usize - 1].vacant
        {
            return false;
        }
        for (i, track) in self.tracks.iter().enumerate() {
            if track.sound.track != i as u16
                || !track.sound.valid()
                || track.layer.track != i as u16
                || !track.layer.valid()
                || !(-24..=24).contains(&track.interval)
                || track.sub > 100
                || (track.duck != 0 && !self.active(track.duck as usize - 1))
                || track.duck == i as u8 + 1
            {
                return false;
            }
            for (j, &id) in self.clips[i].iter().enumerate() {
                if id != EMPTY
                    && (!self.active(id as usize / BANK) || !self.active(i) || j >= self.bars as usize)
                {
                    return false;
                }
            }
        }
        for pattern in &self.patterns {
            let mut used = [0u16; 128];
            for h in pattern {
                if h.repeats > 7 || !(-24..=24).contains(&h.slide) {
                    return false;
                }
                if h.len == 0 {
                    continue;
                }
                if h.key > 127 || !(1..=127).contains(&h.velocity) || h.step as usize + h.len as usize > STEPS
                {
                    return false;
                }
                let span = (((1u32 << h.len) - 1) << h.step) as u16;
                if used[h.key as usize] & span != 0 {
                    return false;
                }
                used[h.key as usize] |= span;
            }
        }
        true
    }

    // V1 and V2 use exactly eight banks, even for smaller songs. V3 uses
    // eighteen banks and reserves flag bit 2 for gaps between occupied slots.
    const BASE: usize = 18 + BARS + BANK * POLY * 4;
    const EXTRA: usize = 2 + BANK * POLY * 2;
    const V1: usize = 8 + LEGACY_TRACKS * Self::BASE;
    const V2: usize = Self::V1 + LEGACY_TRACKS * Self::EXTRA;
    pub const SIZE: usize = 8 + TRACKS * (Self::BASE + Self::EXTRA);
    #[cfg(any(desktop, test))]
    pub fn encode<'a>(&self, out: &'a mut [u8; Self::SIZE]) -> &'a [u8] {
        let expanded = self.count as usize > LEGACY_TRACKS || self.tracks.iter().any(|t| t.vacant);
        let slots = if expanded { TRACKS } else { LEGACY_TRACKS };
        out[..8].copy_from_slice(&[b'O', b'D', b'A', b'W', 1, self.bpm as u8, self.bars, self.count]);
        let mut i = 8;
        for (t, row) in self.tracks[..slots].iter().zip(&self.clips) {
            for s in [t.sound, t.layer] {
                out[i..i + 8].copy_from_slice(&[
                    s.x as u8,
                    (s.x >> 8) as u8,
                    s.y as u8,
                    (s.y >> 8) as u8,
                    s.level,
                    s.pan as u8,
                    s.tone,
                    s.decay,
                ]);
                i += 8;
            }
            out[i] = (t.mute as u8) | ((t.solo as u8) << 1) | ((t.vacant as u8) << 2);
            out[i + 1] = t.interval as u8;
            i += 2;
            out[i..i + BARS].copy_from_slice(row);
            i += BARS;
        }
        for n in self.patterns[..slots * BANK].iter().flatten() {
            out[i..i + 4].copy_from_slice(&[n.step, n.len, n.key, n.velocity]);
            i += 4;
        }
        for t in &self.tracks[..slots] {
            out[i..i + 2].copy_from_slice(&[t.sub, t.duck]);
            i += 2;
        }
        for h in self.patterns[..slots * BANK].iter().flatten() {
            out[i..i + 2].copy_from_slice(&[h.slide as u8, h.repeats]);
            i += 2;
        }
        if expanded {
            out[4] = 3;
            out
        } else if out[Self::V1..Self::V2].iter().any(|&b| b != 0) {
            out[4] = 2;
            &out[..Self::V2]
        } else {
            &out[..Self::V1]
        }
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        const BAD: &str = "Invalid OpenDAW project";
        let slots = match (bytes.get(..5), bytes.len()) {
            (Some(b"ODAW\x01"), Self::V1) | (Some(b"ODAW\x02"), Self::V2) => LEGACY_TRACKS,
            (Some(b"ODAW\x03"), Self::SIZE) => TRACKS,
            _ => return Err(BAD),
        };
        if bytes[7] as usize > slots {
            return Err(BAD);
        }
        let mut song = Self::empty();
        song.bpm = bytes[5] as u16;
        song.bars = bytes[6];
        song.count = bytes[7];
        let mut i = 8;
        for (index, (t, row)) in song.tracks[..slots].iter_mut().zip(&mut song.clips).enumerate() {
            for s in [&mut t.sound, &mut t.layer] {
                let b = &bytes[i..i + 8];
                *s = Sound {
                    track: index as u16,
                    x: u16::from_le_bytes([b[0], b[1]]),
                    y: u16::from_le_bytes([b[2], b[3]]),
                    level: b[4],
                    pan: b[5] as i8,
                    tone: b[6],
                    decay: b[7],
                };
                i += 8;
            }
            if bytes[i] > 7 || (slots == LEGACY_TRACKS && bytes[i] > 3) {
                return Err(BAD);
            }
            t.mute = bytes[i] & 1 != 0;
            t.solo = bytes[i] & 2 != 0;
            t.vacant = bytes[i] & 4 != 0;
            t.interval = bytes[i + 1] as i8;
            i += 2;
            row.copy_from_slice(&bytes[i..i + BARS]);
            i += BARS;
        }
        for n in song.patterns[..slots * BANK].iter_mut().flatten() {
            *n = Hit {
                step: bytes[i],
                len: bytes[i + 1],
                key: bytes[i + 2],
                velocity: bytes[i + 3],
                ..Hit::default()
            };
            i += 4;
        }
        if bytes[4] >= 2 {
            for t in &mut song.tracks[..slots] {
                t.sub = bytes[i];
                t.duck = bytes[i + 1];
                i += 2;
            }
            for n in song.patterns[..slots * BANK].iter_mut().flatten() {
                n.slide = bytes[i] as i8;
                n.repeats = bytes[i + 1];
                i += 2;
            }
        }
        if song.valid() { Ok(song) } else { Err(BAD) }
    }
}
