//! A gesture may exchange several values, but commits as one history entry.
use super::{BANK, BARS, EMPTY, Hit, Result, Song, Track, song::POLY};
use core::mem::swap;

impl Song {
    // Connecting a new instrument and placing its first pattern is one gesture.
    // Repatching an existing row preserves its notes, layers and mix controls.
    pub fn instrument(&self, slot: usize, landmark: usize, bar: usize) -> Result<Edit> {
        let &(x, y) = super::manifold::CENTERS.get(landmark).ok_or("Unknown instrument")?;
        if slot >= super::TRACKS || bar >= self.bars as usize {
            return Err("Invalid track or bar");
        }
        let mut track = self.tracks[slot];
        track.sound.x = x;
        track.sound.y = y;
        track.vacant = false;
        let mut edit = Edit::one(Op::Track(slot, track));
        if !self.active(slot) {
            for i in self.count as usize..slot {
                edit.push(Op::Track(i, Track { vacant: true, ..self.tracks[i] }));
            }
            if slot >= self.count as usize {
                edit.push(Op::Count(slot as u8 + 1));
            }
            edit.push(Op::Clip(slot, bar, (slot * BANK) as u8));
        }
        Ok(edit)
    }

    pub fn place(&self, track: usize, bar: usize, pattern: usize) -> Edit {
        let mut edit = Edit::one(Op::Clip(track, bar, pattern as u8));
        if bar >= self.bars as usize {
            edit.push(Op::Bars(bar as u8 + 1));
        }
        edit
    }

    pub fn move_clip(&self, from: (usize, usize), to: (usize, usize), copy: bool) -> Result<Edit> {
        let pattern = self.clips[from.0][from.1];
        if pattern == EMPTY {
            return Err("No clip to move");
        }
        let mut edit = self.place(to.0, to.1, pattern as usize);
        if !copy && from != to {
            edit.push(Op::Clip(from.0, from.1, EMPTY));
        }
        Ok(edit)
    }

    pub fn remove_last_bar(&self) -> Edit {
        let bars = self.bars.saturating_sub(1).max(1);
        let mut edit = Edit::one(Op::Bars(bars));
        for b in bars as usize..self.bars as usize {
            for t in 0..self.count as usize {
                if self.clips[t][b] != EMPTY {
                    edit.push(Op::Clip(t, b, EMPTY));
                }
            }
        }
        edit
    }

    pub fn clear(&self, id: usize) -> Edit {
        let mut edit = Edit::one(Op::Note(id, 0, Hit::default()));
        for i in 1..POLY {
            edit.push(Op::Note(id, i, Hit::default()));
        }
        edit
    }

    pub fn velocity(&self, id: usize, step: u8, velocity: u8) -> Result<Edit> {
        let mut group = None;
        for (i, h) in self.patterns[id].iter().enumerate() {
            if h.len == 0 || h.step != step {
                continue;
            }
            let op = Op::Note(id, i, Hit { velocity, ..*h });
            match &mut group {
                Some(e) => Edit::push(e, op),
                None => group = Some(Edit::one(op)),
            }
        }
        group.ok_or("Draw a note above this velocity lane first")
    }

    pub fn duplicate(&self, bar: usize) -> Result<Edit> {
        if self.bars as usize >= BARS {
            return Err("Song is full");
        }
        let mut edit = Edit::one(Op::Bars(self.bars + 1));
        for t in 0..self.count as usize {
            edit.push(Op::Clip(t, self.bars as usize, self.clips[t][bar]));
        }
        Ok(edit)
    }

    pub fn variation(&self, track: usize, bar: usize) -> Result<Edit> {
        let id = self.clips[track][bar];
        if id == EMPTY {
            return Err("Select a clip first");
        }
        let new = (track * BANK..(track + 1) * BANK)
            .find(|&p| {
                self.patterns[p].iter().all(|n| n.len == 0)
                    && !self.clips.iter().any(|row| row.contains(&(p as u8)))
            })
            .ok_or("All eight pattern slots on this track are in use")?;
        let mut edit = Edit::one(Op::Clip(track, bar, new as u8));
        for (i, &n) in self.patterns[id as usize].iter().enumerate() {
            if n.len != 0 {
                edit.push(Op::Note(new, i, n));
            }
        }
        Ok(edit)
    }
}

// Every primitive exchanges one musical value with its previous value. A vacant
// slot represents insertion/deletion. The inverse of a sequence runs backwards.
#[derive(Clone, Copy)]
pub enum Op {
    Bpm(u16),
    Bars(u8),
    Count(u8),
    Track(usize, Track),
    Clip(usize, usize, u8),
    Note(usize, usize, Hit),
}
impl Op {
    fn exchange(&mut self, s: &mut Song) {
        match self {
            Self::Bpm(v) => swap(v, &mut s.bpm),
            Self::Bars(v) => swap(v, &mut s.bars),
            Self::Count(v) => swap(v, &mut s.count),
            Self::Track(i, v) => swap(v, &mut s.tracks[*i]),
            Self::Clip(t, b, v) => swap(v, &mut s.clips[*t][*b]),
            Self::Note(p, i, v) => swap(v, &mut s.patterns[*p][*i]),
        }
    }
}
#[derive(Clone, Copy)]
pub struct Edit {
    ops: [Op; POLY + 1],
    len: usize,
}
impl Edit {
    pub const fn one(op: Op) -> Self {
        Self { ops: [op; POLY + 1], len: 1 }
    }
    pub fn push(&mut self, op: Op) {
        self.ops[self.len] = op;
        self.len += 1;
    }
    fn exchange(&mut self, s: &mut Song) {
        let ops = &mut self.ops[..self.len];
        for op in ops.iter_mut() {
            op.exchange(s);
        }
        ops.reverse();
    }
    // Drag updates evaluate against the same base. Only pointer-up commits.
    pub fn preview(mut self, base: &Song) -> Result<Song> {
        let mut s = *base;
        self.exchange(&mut s);
        if s.valid() { Ok(s) } else { Err("Invalid edit or overlapping notes") }
    }
}

pub(super) const DEPTH: usize = 128;
pub struct History {
    edits: [Edit; DEPTH],
    cursor: usize,
    len: usize,
}
impl History {
    pub const fn new() -> Self {
        Self { edits: [Edit::one(Op::Bars(1)); DEPTH], cursor: 0, len: 0 }
    }
    pub fn commit(&mut self, s: &mut Song, mut edit: Edit) -> Result<bool> {
        let mut next = *s;
        edit.exchange(&mut next);
        if next == *s {
            return Ok(false);
        }
        if !next.valid() {
            return Err("Invalid edit or overlapping notes");
        }
        if self.cursor == DEPTH {
            self.edits.rotate_left(1);
            self.cursor -= 1;
        }
        self.edits[self.cursor] = edit;
        self.cursor += 1;
        self.len = self.cursor;
        *s = next;
        Ok(true)
    }
    pub fn undo(&mut self, s: &mut Song) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        self.edits[self.cursor].exchange(s);
        true
    }
    pub fn redo(&mut self, s: &mut Song) -> bool {
        if self.cursor == self.len {
            return false;
        }
        self.edits[self.cursor].exchange(s);
        self.cursor += 1;
        true
    }
}

// An inversion raises the lowest notes by an octave. Once placed, each
// voice remains an ordinary note, so the piano roll can edit it directly.
pub const CHORDS: &[(&str, &[u8])] = &[
    ("Note", &[0]),
    ("Maj", &[0, 4, 7]),
    ("Min", &[0, 3, 7]),
    ("Maj7", &[0, 4, 7, 11]),
    ("Min7", &[0, 3, 7, 10]),
    ("Dom7", &[0, 4, 7, 10]),
    ("Sus2", &[0, 2, 7]),
    ("Sus4", &[0, 5, 7]),
    ("Dim", &[0, 3, 6]),
    ("Add9", &[0, 4, 7, 14]),
    ("Min9", &[0, 3, 10, 14]),
];

pub fn voicing(root: Hit, quality: usize, inversion: usize) -> Result<[Hit; 4]> {
    let intervals = CHORDS.get(quality).ok_or("Unknown chord")?.1;
    let mut notes = [Hit::default(); 4];
    for (i, &delta) in intervals.iter().enumerate() {
        let key = root.key + delta + if i < inversion % intervals.len() { 12 } else { 0 };
        if key > 127 {
            return Err("Lower the root to fit this chord");
        }
        notes[i] = Hit { key, ..root };
    }
    Ok(notes)
}

impl Song {
    pub fn stamp(&self, id: usize, notes: [Hit; 4]) -> Result<Edit> {
        let mut slots = self.patterns[id].iter().enumerate().filter(|(_, h)| h.len == 0);
        let mut edit: Option<Edit> = None;
        for hit in notes.into_iter().filter(|h| h.len > 0) {
            let (i, _) = slots.next().ok_or("Pattern full")?;
            let op = Op::Note(id, i, hit);
            if let Some(group) = &mut edit {
                group.push(op);
            } else {
                edit = Some(Edit::one(op));
            }
        }
        edit.ok_or("No notes to place")
    }
}
