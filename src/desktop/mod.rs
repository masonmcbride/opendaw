// Shared desktop interaction. Hosts translate OS events into Input and consume Draw and PCM.
use crate::engine::*;
use core::sync::atomic::Ordering::Relaxed;
mod audio;
mod engines;
use crate::engine::processor::Processor;
use engines::{Engines, Module};
mod view;
use view::*;
#[cfg(all(target_os = "macos", not(test)))]
mod macos;
#[cfg(all(windows, not(test)))]
mod windows;
// Hosts own file pickers and durable writes. The editor never receives a native window handle.
#[derive(Copy, Clone, PartialEq)]
enum FileAction {
    Open,
    Save,
    Export,
    Engine,
}
trait Documents {
    fn confirm_discard(&self) -> bool;
    fn choose(&self, action: FileAction) -> Option<Path>;
    fn read(&self, path: &Path) -> Result<Song>;
    fn load_engine(&self, path: &Path) -> Result<Module>;
    fn write(&self, path: &Path, song: &Song, wav: Option<Processor>) -> Result<()>;
}
fn encode(song: &Song, wav: Option<Processor>, mut send: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
    if let Some(processor) = wav {
        Plan::with_processor(song, processor).export(send)
    } else {
        let mut buf = [0; Song::SIZE];
        send(song.encode(&mut buf))
    }
}

type Path = [u16; 1024];
fn wide<const N: usize>(s: &str) -> [u16; N] {
    let mut out = [0; N];
    for (x, ch) in out.iter_mut().take(N - 1).zip(s.encode_utf16()) {
        *x = ch;
    }
    out
}
use Action as A;
const GUIDE: &str = "";
const fn default_keys() -> [u8; TRACKS] {
    let mut keys = [58; TRACKS];
    keys[1] = 30;
    keys[2] = 30;
    keys[3] = 30;
    keys[4] = 42;
    keys
}
#[derive(Clone, Copy, PartialEq)]
enum Menu {
    File,
    Instruments(usize),
}

#[derive(Clone, Copy, Default)]
struct Brush {
    quality: usize,
    inversion: usize,
    repeats: u8,
    slide: i8,
}
impl Brush {
    fn notes(self, key: u8, step: u8, len: u8) -> Result<[Hit; 4]> {
        let velocity = if self.quality == 0 { 98 } else { 78 };
        let root = Hit { key, step, len, velocity, slide: self.slide, repeats: self.repeats };
        voicing(root, self.quality, self.inversion)
    }
}

#[derive(Clone, Copy)]
enum Looping {
    Song,
    Selected,
    Range(usize, usize), // Inclusive first bar, exclusive last bar.
}

struct Ui {
    engines: Engines,
    song: Song,
    history: History,
    path: Path,
    demo: bool,
    menu: Option<Menu>,
    bpm_entry: Option<u16>,
    table: Option<usize>,
    saved: Song,
    looping: Looping,
    ruler_end: usize,
    brushes: [Brush; TRACKS],
    layer: [bool; TRACKS],
    track: usize,
    bar: usize,
    page: usize,
    choice: [usize; TRACKS],
    low: [u8; TRACKS],
    draft: Option<Song>,
    edit: Option<Edit>,
    drag: Action,
    origin: (i32, i32),
    copy: bool,
    layout: Layout,
    message: &'static str,
    map: [u32; MAP * MAP],
}
impl Ui {
    fn new() -> Self {
        Self {
            engines: Engines::default(),
            song: Song::initial(true),
            history: History::new(),
            path: [0; 1024],
            demo: true,
            menu: None,
            bpm_entry: None,
            table: None,
            saved: Song::initial(true),
            looping: Looping::Song,
            ruler_end: 0,
            brushes: [Brush::default(); TRACKS],
            layer: [false; TRACKS],
            track: 0,
            bar: 0,
            page: 0,
            choice: core::array::from_fn(|i| i * BANK),
            low: default_keys(),
            draft: None,
            edit: None,
            drag: A::None,
            origin: (0, 0),
            copy: false,
            layout: Layout::new(),
            message: GUIDE,
            map: map_pixels(),
        }
    }
    fn reset(&mut self, s: Song, path: Path) {
        self.song = s;
        self.path = path;
        self.demo = false;
        self.menu = None;
        self.table = None;
        self.bpm_entry = None;
        self.saved = self.song;
        self.track = (0..TRACKS).find(|&i| self.song.active(i)).unwrap_or(0);
        self.bar = 0;
        self.page = 0;
        self.choice = core::array::from_fn(|i| i * BANK);
        self.low = default_keys();
        self.history = History::new();
        self.layer = [false; TRACKS];
        self.looping = Looping::Song;
        self.brushes = [Brush::default(); TRACKS];
        for i in 0..self.song.count as usize {
            if let Some(p) = self.song.clips[i].iter().find(|&&p| p != EMPTY) {
                self.choice[i] = *p as usize;
                // A bass phrase can cross an octave boundary. Frame its range
                // instead of hiding high notes above the first pitch's octave.
                let notes = self.song.clips[i]
                    .iter()
                    .copied()
                    .filter(|&p| p != EMPTY)
                    .flat_map(|p| self.song.patterns[p as usize].iter())
                    .filter(|n| n.len > 0);
                let mut bounds: Option<(u8, u8)> = None;
                for n in notes {
                    let (lo, hi) = bounds.unwrap_or((n.key, n.key));
                    bounds = Some((lo.min(n.key), hi.max(n.key)));
                }
                if let Some((lo, hi)) = bounds {
                    self.low[i] = ((lo as i32 + hi as i32 - 15) / 2).clamp(0, 112) as u8;
                }
            }
        }
        audio::PLAY.store(false, Relaxed);
        self.engines.publish(&self.song);
        audio::seek(0);
        self.message = GUIDE;
    }
    fn id(&self) -> usize {
        let p = self.song.clips[self.track][self.bar];
        if p == EMPTY { self.choice[self.track] } else { p as usize }
    }
    fn changed(&mut self) {
        if !self.song.active(self.track) {
            self.track = (0..TRACKS).find(|&i| self.song.active(i)).unwrap_or(0);
        }
        self.bar = self.bar.min(self.song.bars as usize - 1);
        self.page = self.bar / 16;
        if let Looping::Range(first, last) = self.looping {
            let count = self.song.bars as usize;
            self.looping = Looping::Range(first.min(count - 1), last.min(count));
        }
        for i in 0..TRACKS {
            if !self.song.active(self.choice[i] / BANK) {
                self.choice[i] = i * BANK;
            }
        }
        self.choice[self.track] = self.id();
        self.engines.publish(&self.song);
    }
    fn commit(&mut self, edit: Edit) -> Result<()> {
        if self.history.commit(&mut self.song, edit)? {
            self.changed();
        }
        Ok(())
    }
    fn pitch(&self) -> u8 {
        self.song.patterns[self.id()].iter().find(|n| n.len > 0).map_or(self.low[self.track] + 6, |n| n.key)
    }
    fn assign(&mut self, p: usize) -> Result<()> {
        self.choice[self.track] = p;
        self.commit(self.song.place(self.track, self.bar, p))?;
        Ok(())
    }
    fn finish(&mut self, cancel: bool) {
        self.drag = A::None;
        self.draft = None;
        if let Some(edit) = self.edit.take() {
            if !cancel {
                if let Err(msg) = self.commit(edit) {
                    self.message = msg;
                }
            }
            self.engines.publish(&self.song);
        }
    }
    fn gesture(&mut self, x: i32, y: i32) -> Result<()> {
        let t = self.track;
        let id = self.id();
        let mut track = self.song.tracks[t];
        let (ox, oy) = self.origin;
        let step = ((ox - GX) / GW).clamp(0, 15) as u8;
        let mut edit = match self.drag {
            A::Seek(_) => {
                let pos = self.page * 16 + ((x - AX) / CW).clamp(0, 15) as usize;
                self.ruler_end = pos.min(self.song.bars as usize - 1);
                return Ok(());
            }
            A::Clip => {
                if x < AX || x >= AX + 16 * CW || y < AY || !self.song.active(((y - AY) / RH) as usize) {
                    self.draft = None;
                    self.edit = None;
                    self.engines.publish(&self.song);
                    return Ok(());
                }
                let dst = ((y - AY) / RH) as usize;
                let bar = self.page * 16 + ((x - AX) / CW) as usize;
                if self.song.clips[t][self.bar] == EMPTY {
                    self.song.place(dst, bar, id)
                } else {
                    self.song.move_clip((t, self.bar), (dst, bar), self.copy)?
                }
            }
            A::Roll => {
                let key = self.low[t] + 15 - ((oy - GY) / GH) as u8;
                let pattern = &self.song.patterns[id];
                let old = pattern
                    .iter()
                    .position(|n| n.len > 0 && n.key == key && n.step <= step && step < n.step + n.len);
                let mut n = old.map_or(Hit { step, len: 1, key, ..Hit::default() }, |i| pattern[i]);
                let edge = GX + GW * (n.step + n.len) as i32;
                if old.is_some() && ox < edge - 12 {
                    let dst = ((x - GX) / GW).clamp(0, 15);
                    let row = ((y - GY) / GH).clamp(0, 15);
                    n.step = (n.step as i32 + dst - step as i32).clamp(0, 16 - n.len as i32) as u8;
                    n.key = self.low[t] + 15 - row as u8;
                } else {
                    let next = pattern
                        .iter()
                        .filter(|h| h.len > 0 && h.key == key && h.step > n.step)
                        .map(|h| h.step)
                        .min()
                        .unwrap_or(16);
                    n.len = (((x - GX) / GW + 1).clamp(n.step as i32 + 1, next as i32) as u8) - n.step;
                }
                if let Some(i) = old {
                    Edit::one(Op::Note(id, i, n))
                } else {
                    self.song.stamp(id, self.brushes[t].notes(key, step, n.len)?)?
                }
            }
            A::Velocity => {
                let v = ((VY + VH - y) * 127 / VH).clamp(1, 127) as u8;
                self.song.velocity(id, step, v)?
            }
            A::Tone | A::Slider(_) => {
                let s = if self.layer[t] { &mut track.layer } else { &mut track.sound };
                let v = ((x - MX) * 100 / (MAP as i32 - 1)).clamp(0, 100) as u8;
                match self.drag {
                    A::Tone => {
                        s.x = ((x - MX) * 1000 / (MAP as i32 - 1)).clamp(0, 1000) as u16;
                        s.y = ((y - MY) * 1000 / (MAP as i32 - 1)).clamp(0, 1000) as u16;
                    }
                    A::Slider(4) => track.sub = v,
                    A::Slider(0) => s.tone = v,
                    A::Slider(1) => s.decay = v,
                    A::Slider(2) => s.pan = (v as i16 * 2 - 100) as i8,
                    _ => s.level = v,
                }
                Edit::one(Op::Track(t, track))
            }
            _ => return Ok(()),
        };
        if self.drag == A::Roll && self.song.clips[t][self.bar] == EMPTY {
            edit.push(Op::Clip(t, self.bar, id as u8));
        }
        let draft = edit.preview(&self.song)?;
        if self.draft.as_ref() != Some(&draft) {
            self.engines.publish(&draft);
            if matches!(self.drag, A::Tone | A::Slider(_)) && !audio::PLAY.load(Relaxed) {
                audio::glide(draft.tracks[t], self.pitch(), self.draft.is_some());
            }
            self.draft = Some(draft);
            self.edit = Some(edit);
        }
        Ok(())
    }
    fn action(
        &mut self,
        documents: &impl Documents,
        a: A,
        x: i32,
        y: i32,
        right: bool,
        ctrl: bool,
    ) -> Result<()> {
        self.message = GUIDE;
        let t = self.track;
        let b = self.bar;
        match a {
            A::None => {}
            A::Play => {
                audio::PLAY.fetch_xor(true, Relaxed);
            }
            A::Loop => {
                self.looping = match self.looping {
                    Looping::Song => Looping::Selected,
                    _ => Looping::Song,
                };
            }
            A::Stop => {
                audio::PLAY.store(false, Relaxed);
                audio::seek(0);
            }
            A::New | A::Open => {
                if self.discard(documents) {
                    if a == A::New {
                        self.reset(Song::initial(false), [0; 1024]);
                    } else if let Some(path) = documents.choose(FileAction::Open) {
                        self.reset(documents.read(&path)?, path);
                    }
                }
            }
            A::LoadEngine => {
                if let Some(path) = documents.choose(FileAction::Engine) {
                    let module = documents.load_engine(&path)?;
                    self.engines.switch(&self.song, Some(module))?;
                    self.message = "Processing engine loaded";
                }
            }
            A::Builtin => {
                self.engines.switch(&self.song, None)?;
                self.message = "Built-in processing engine active";
            }
            A::Save | A::SaveAs | A::Export => {
                let wav = a == A::Export;
                let path = if a == A::Save && self.path[0] != 0 {
                    self.path
                } else if let Some(p) =
                    documents.choose(if wav { FileAction::Export } else { FileAction::Save })
                {
                    p
                } else {
                    return Ok(());
                };
                if wav && path == self.path {
                    return Err("Choose a different WAV file");
                }
                documents.write(&path, &self.song, wav.then(|| self.engines.processor()))?;
                if wav {
                    self.message = "Stereo WAV exported with release tails";
                } else {
                    self.saved = self.song;
                    self.path = path;
                    self.message = "Project saved";
                }
            }
            A::Undo | A::Redo => {
                let ok = if a == A::Undo {
                    self.history.undo(&mut self.song)
                } else {
                    self.history.redo(&mut self.song)
                };
                if ok {
                    self.changed();
                    self.message = if a == A::Undo { "Undo" } else { "Redo" };
                } else {
                    self.message = "No more edits in that direction";
                }
            }
            A::Tempo(n) => {
                let v = (self.song.bpm as i32 + n * if ctrl { 10 } else { 1 }).clamp(40, 240);
                self.commit(Edit::one(Op::Bpm(v as u16)))?;
            }
            A::Duplicate => {
                let edit = self.song.duplicate(b)?;
                self.bar = self.song.bars as usize;
                self.commit(edit)?;
                self.message = "Appended a linked copy of the selected bar across all tracks.";
            }
            A::Bar(delta) => {
                let n = (self.song.bars as i32 + delta).clamp(1, BARS as i32) as u8;
                let edit = if delta < 0 { self.song.remove_last_bar() } else { Edit::one(Op::Bars(n)) };
                if n > self.song.bars {
                    self.bar = n as usize - 1;
                }
                self.commit(edit)?;
            }
            A::Page(d) => self.page = (self.page as i32 + d).clamp(0, 7) as usize,
            A::Seek(pos) => {
                if pos < self.song.bars as usize {
                    if ctrl {
                        self.looping = Looping::Range(self.bar.min(pos), self.bar.max(pos) + 1);
                        audio::seek(self.bar.min(pos));
                    } else {
                        if let Looping::Range(a, b) = self.looping {
                            if !(a..b).contains(&pos) {
                                self.looping = Looping::Song;
                            }
                        }
                        self.bar = pos;
                        self.ruler_end = pos;
                        self.drag = A::Seek(pos);
                        audio::seek(pos);
                        self.choice[t] = self.id();
                    }
                }
            }
            A::Quality(_) | A::Invert | A::Repeats(_) | A::Slide(_) | A::ResetBrush => {
                let brush = &mut self.brushes[t];
                match a {
                    A::Quality(d) => {
                        brush.quality = (brush.quality as i32 + d).rem_euclid(CHORDS.len() as i32) as usize;
                        brush.inversion = 0;
                    }
                    A::Invert => brush.inversion = (brush.inversion + 1) % CHORDS[brush.quality].1.len(),
                    A::Repeats(d) => brush.repeats = (brush.repeats as i32 + d).clamp(0, 7) as u8,
                    A::Slide(d) => brush.slide = (brush.slide + if ctrl { d * 12 } else { d }).clamp(-24, 24),
                    _ => *brush = Brush::default(),
                }
            }
            A::Duck => {
                let mut track = self.song.tracks[t];
                let mut source = track.duck;
                loop {
                    source = (source + 1) % (self.song.count + 1);
                    if source == 0 || (source as usize != t + 1 && self.song.active(source as usize - 1)) {
                        break;
                    }
                }
                track.duck = source;
                self.commit(Edit::one(Op::Track(t, track)))?;
            }
            A::Select(i) => {
                self.track = i;
                self.choice[i] = self.id();
            }
            A::Mute(i) | A::Solo(i) => {
                let mut tr = self.song.tracks[i];
                if a == A::Mute(i) {
                    tr.mute = !tr.mute;
                } else {
                    tr.solo = !tr.solo;
                }
                self.commit(Edit::one(Op::Track(i, tr)))?;
            }
            A::File => self.menu = Some(Menu::File),
            A::Picker(slot) => self.menu = Some(Menu::Instruments(slot)),
            A::Patch(slot, index) => {
                let was_empty = !self.song.active(slot);
                let edit = self.song.instrument(slot, index, b)?;
                self.track = slot;
                self.layer[slot] = false;
                if was_empty {
                    self.low[slot] = match index {
                        3 | 6 | 7 => 30,
                        8 => 42,
                        _ => 58,
                    };
                }
                self.commit(edit)?;
                if !audio::PLAY.load(Relaxed) {
                    audio::audition(self.song.tracks[slot], self.pitch(), 106);
                }
            }
            A::TypeTempo => self.bpm_entry = Some(0),
            A::Display(table) => self.table = table.then_some(0),
            A::Rows(delta) => {
                let count = self.song.patterns[self.id()].iter().filter(|n| n.len > 0).count();
                let last = count.saturating_sub(1) / TABLE_ROWS;
                let page = self.table.unwrap_or(0).min(last);
                self.table = Some((page as i32 + delta).clamp(0, last as i32) as usize);
            }
            A::Reveal(index) => {
                let h = self.song.patterns[self.id()][index];
                if h.len > 0 {
                    self.low[t] = h.key.saturating_sub(7).min(112);
                    self.table = None;
                    if !audio::PLAY.load(Relaxed) {
                        let mut notes = [Hit::default(); 4];
                        notes[0] = h;
                        audio::preview(
                            self.song.tracks[t],
                            notes,
                            h.len as u32 * manifold::RATE * 15 / self.song.bpm as u32,
                            false,
                        );
                    }
                }
            }
            A::Layer(on) => {
                self.layer[t] = on;
                if on && self.song.tracks[t].layer.level == 0 {
                    let mut tr = self.song.tracks[t];
                    tr.layer.level = 30;
                    self.commit(Edit::one(Op::Track(t, tr)))?;
                }
                if !audio::PLAY.load(Relaxed) {
                    audio::audition(self.song.tracks[t], self.pitch(), 106);
                }
            }
            A::Interval(delta) => {
                let mut tr = self.song.tracks[t];
                tr.interval = (tr.interval + if ctrl { 12 * delta } else { delta }).clamp(-24, 24);
                self.commit(Edit::one(Op::Track(t, tr)))?;
                if !audio::PLAY.load(Relaxed) {
                    audio::audition(tr, self.pitch(), 106);
                }
            }
            A::Pattern(p) => self.assign(p)?,
            A::Fork => {
                self.commit(self.song.variation(t, b)?)?;
                self.message = "Independent copy. Editing this pattern will leave the original alone.";
            }
            A::Clear => {
                let id = self.id();
                self.commit(self.song.clear(id))?;
                self.message = "Cleared this pattern in all uses. Undo restores it.";
            }
            A::Octave(n) => self.low[t] = (self.low[t] as i32 + n).clamp(0, 112) as u8,
            A::Preview => audio::audition(self.song.tracks[t], self.pitch(), 106),
            A::Clip => {
                let track = ((y - AY) / RH) as usize;
                let bar = self.page * 16 + ((x - AX) / CW) as usize;
                if !self.song.active(track) {
                    return Ok(());
                }
                self.track = track;
                let p = self.song.clips[track][bar];
                if right {
                    if p != EMPTY {
                        self.commit(Edit::one(Op::Clip(track, bar, EMPTY)))?;
                    }
                    return Ok(());
                }
                // Selecting an empty bar beyond the end extends the arrangement atomically.
                if bar >= self.song.bars as usize {
                    let edit = self.song.place(track, bar, self.choice[track]);
                    self.bar = bar;
                    self.commit(edit)?;
                    return Ok(());
                }
                self.bar = bar;
                self.choice[track] = self.id();
                self.drag = A::Clip;
                self.origin = (x, y);
                self.copy = ctrl;
                self.gesture(x, y)?;
            }
            A::Key | A::Roll | A::Tone | A::Velocity | A::Slider(_) => {
                if a == A::Key || a == A::Roll {
                    let key = self.low[t] + 15 - ((y - GY) / GH) as u8;
                    if right && a == A::Roll {
                        let id = self.id();
                        let step = ((x - GX) / GW) as u8;
                        if let Some(i) = self.song.patterns[id].iter().position(|h| {
                            h.key == key && h.len != 0 && step >= h.step && step < h.step + h.len
                        }) {
                            self.commit(Edit::one(Op::Note(id, i, Hit::default())))?;
                        }
                        return Ok(());
                    }
                    let step = ((x - GX) / GW).clamp(0, 15) as u8;
                    let brush = self.brushes[t];
                    let id = self.id();
                    let existing =
                        self.song.patterns[id].iter().copied().enumerate().find(|(_, n)| {
                            n.len > 0 && n.key == key && n.step <= step && step < n.step + n.len
                        });
                    let mut notes = [Hit::default(); 4];
                    if let (A::Roll, Some((i, mut hit))) = (a, existing) {
                        if ctrl {
                            hit.slide = brush.slide;
                            hit.repeats = brush.repeats;
                            self.commit(Edit::one(Op::Note(id, i, hit)))?;
                            self.message = "Applied roll and slide to this note in every linked copy.";
                        }
                        notes[0] = hit;
                    } else {
                        notes = brush.notes(key, step, 1)?;
                    }
                    if a == A::Key || !audio::PLAY.load(Relaxed) {
                        let ticks = notes[0].len as u32;
                        let gate = if notes[0].repeats > 0 {
                            ticks * manifold::RATE * 15 / self.song.bpm as u32
                        } else {
                            manifold::RATE * 2 / 5
                        };
                        audio::preview(self.song.tracks[t], notes, gate, false);
                    }
                    if a == A::Key || (ctrl && existing.is_some()) {
                        return Ok(());
                    }
                }
                self.drag = a;
                self.origin = (x, y);
                self.gesture(x, y)?;
            }
        }
        Ok(())
    }

    fn discard(&self, documents: &impl Documents) -> bool {
        self.song == self.saved || documents.confirm_discard()
    }
    fn title(&self) -> PathTitle {
        let mut title = [0; 1100];
        let start = if self.song != self.saved {
            title[0] = 42;
            title[1] = 32;
            2
        } else {
            0
        };
        let path = if self.path[0] != 0 {
            self.path
        } else if self.demo {
            wide("after-hours.od")
        } else {
            wide("Untitled")
        };
        let i = path.iter().rposition(|&c| c == 92 || c == 47).map_or(0, |i| i + 1);
        title[start..start + path.len() - i].copy_from_slice(&path[i..]);
        title
    }

    fn input(&mut self, documents: &impl Documents, input: Input) -> bool {
        if let Some(value) = self.bpm_entry {
            match input {
                Input::Cancel => {
                    self.bpm_entry = None;
                    return true;
                }
                Input::Key(Key::Char(ch), false, _) if ch.is_ascii_digit() => {
                    if value < 100 {
                        self.bpm_entry = Some(value * 10 + (ch as u16 - 48));
                    }
                    return true;
                }
                Input::Key(Key::Char('\x08' | '\x7f'), _, _) => {
                    self.bpm_entry = Some(value / 10);
                    return true;
                }
                Input::Key(Key::Char('\r' | '\n'), _, _) | Input::Down(..) => {
                    self.bpm_entry = None;
                    if value != 0 && !(40..=240).contains(&value) {
                        self.message = "Tempo range is 40 to 240 BPM";
                        return true;
                    }
                    if value != 0 {
                        if let Err(msg) = self.commit(Edit::one(Op::Bpm(value))) {
                            self.message = msg;
                        }
                    }
                    if matches!(input, Input::Key(..)) {
                        return true;
                    }
                }
                _ => return false,
            }
        }
        let dismiss = self.menu.is_some();
        if dismiss {
            match input {
                Input::Down(x, y, right, _) => {
                    self.menu = None;
                    if right
                        || !matches!(
                            self.layout.hit(x, y),
                            A::New
                                | A::Open
                                | A::Save
                                | A::SaveAs
                                | A::Export
                                | A::LoadEngine
                                | A::Builtin
                                | A::Patch(..)
                        )
                    {
                        return true;
                    }
                }
                Input::Cancel => {
                    self.menu = None;
                    return true;
                }
                Input::Key(..) => {
                    self.menu = None;
                }
                _ => return false,
            }
        }
        let (action, x, y, right, modifier) = match input {
            Input::Cancel => {
                self.finish(true);
                return true;
            }
            Input::Drag(x, y) | Input::Up(x, y) if self.drag != A::None => {
                // A host can coalesce motion events. Always use the release position
                // for the final edit, even when no drag event reached the editor.
                let released = matches!(input, Input::Up(..));
                if let Err(msg) = self.gesture(x, y) {
                    self.message = msg;
                    if released {
                        self.finish(true);
                    }
                    return true;
                }
                if !released {
                    return true;
                }
                if self.drag == A::Clip && self.edit.is_some() {
                    self.track = ((y - AY) / RH) as usize;
                    self.bar = self.page * 16 + ((x - AX) / CW) as usize;
                }
                if let A::Seek(start) = self.drag {
                    if start != self.ruler_end {
                        let first = start.min(self.ruler_end);
                        self.looping = Looping::Range(first, start.max(self.ruler_end) + 1);
                        audio::seek(first);
                    }
                }
                self.finish(false);
                self.sync_loop();
                return true;
            }
            Input::Key(k, m, shift) if self.drag == A::None => (shortcut(k, m, shift), 0, 0, false, m),
            Input::Scroll(n) if self.drag == A::None => {
                (if self.table.is_some() { A::Rows(-n) } else { A::Octave(n) }, 0, 0, false, false)
            }
            Input::Down(x, y, right, m) if self.drag == A::None => {
                let a = self.layout.hit(x, y);
                if right && !matches!(a, A::Clip | A::Roll) {
                    return false;
                }
                (a, x, y, right, m)
            }
            _ => return false,
        };
        if action == A::None {
            return dismiss;
        }
        if let Err(msg) = self.action(documents, action, x, y, right, modifier) {
            self.message = msg;
            self.finish(true);
        }
        if self.table.is_some()
            && matches!(action, A::Pattern(_) | A::Select(_) | A::Clip | A::Seek(_) | A::Patch(..))
        {
            self.table = Some(0);
        }
        self.sync_loop();
        true
    }
    fn loop_bounds(&self) -> Option<(usize, usize)> {
        if let A::Seek(start) = self.drag {
            if start != self.ruler_end {
                return Some((start.min(self.ruler_end), start.max(self.ruler_end) + 1));
            }
        }
        match self.looping {
            Looping::Song => None,
            Looping::Selected => Some((self.bar, self.bar + 1)),
            Looping::Range(a, b) => Some((a, b)),
        }
    }
    fn sync_loop(&self) {
        audio::focus(self.loop_bounds());
    }
}
type PathTitle = [u16; 1100];
enum Input {
    Key(Key, bool, bool),
    Scroll(i32),
    Down(i32, i32, bool, bool),
    Drag(i32, i32),
    Up(i32, i32),
    Cancel,
}
enum Key {
    Char(char),
    Home,
    Up,
    Down,
    Plus,
    Minus,
}
fn shortcut(key: Key, ctrl: bool, shift: bool) -> Action {
    use Key::*;
    match (key, ctrl, shift) {
        (Char(' '), _, _) => A::Play,
        (Home, _, _) => A::Stop,
        (Char('Z'), true, false) => A::Undo,
        (Char('Y'), true, _) | (Char('Z'), true, true) => A::Redo,
        (Char('S'), true, true) => A::SaveAs,
        (Char('S'), true, false) => A::Save,
        (Char('O'), true, _) => A::Open,
        (Char('N'), true, _) => A::New,
        (Char('D'), true, _) => A::Duplicate,
        (Char('E'), true, _) => A::Export,
        (Char('R'), true, false) => A::LoadEngine,
        (Char('R'), true, true) => A::Builtin,
        (Char('M'), false, _) => A::Preview,
        (Char('L'), false, _) => A::Loop,
        (Plus, _, _) => A::Tempo(1),
        (Minus, _, _) => A::Tempo(-1),
        (Up, _, _) => A::Octave(12),
        (Down, _, _) => A::Octave(-12),
        _ => A::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    // The native host has one device and one publication slot.
    static DEVICE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    // A headless host exercises the actual editor. No window, dialogs or audio device.
    #[derive(Default)]
    struct Headless {
        project: RefCell<Vec<u8>>,
        labels: RefCell<Vec<String>>,
    }
    impl Canvas for Headless {
        fn submit(&self, command: Draw<'_>) {
            match command {
                Draw::Text(_, _, text, _, _) => self.labels.borrow_mut().push(text.into()),
                Draw::Rect(_, _, w, h, _) => assert!(w > 0 && h > 0),
                Draw::Field(_, _, size, data) => assert_eq!(size as usize * size as usize, data.len()),
            }
        }
    }
    impl Documents for Headless {
        fn confirm_discard(&self) -> bool {
            true
        }
        fn choose(&self, _: FileAction) -> Option<Path> {
            Some(wide("example.odaw"))
        }
        fn load_engine(&self, _: &Path) -> Result<Module> {
            unsafe { Module::bind(1, Some(silent), release) }
        }
        fn read(&self, _: &Path) -> Result<Song> {
            Song::decode(&self.project.borrow())
        }
        fn write(&self, _: &Path, song: &Song, wav: Option<Processor>) -> Result<()> {
            self.project.borrow_mut().clear();
            encode(song, wav, |b| {
                self.project.borrow_mut().extend_from_slice(b);
                Ok(())
            })
        }
    }

    #[test]
    fn editor_round_trip_without_native_services() {
        let _device = DEVICE.lock().unwrap();
        // Match the desktop's fixed storage for history, the map and plan buffers.
        std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(|| {
                let host = Headless::default();
                let mut ui = Ui::new();
                ui.draw(&host);
                assert!(host.labels.borrow().iter().any(|s| s == "Arrangement"));
                let original = ui.song;
                let primary = |key| Input::Key(Key::Char(key), true, false);
                assert!(ui.input(&host, primary('D')));
                let linked = ui.song;
                assert_eq!(linked.bars, 2);
                assert!(ui.input(&host, Input::Down(564, 525, false, false)));
                assert_ne!(ui.song.clips[0][0], ui.song.clips[0][1]);
                let split = ui.song;
                let (x, y) = (GX + 10, GY + 8);
                for event in
                    [Input::Down(x, y, false, false), Input::Drag(x + GW, y), Input::Up(x + 3 * GW, y)]
                {
                    assert!(ui.input(&host, event));
                }
                let edited = ui.song;
                let added = Hit { step: 0, len: 4, key: 73, velocity: 98, ..Hit::default() };
                assert!(edited.patterns[ui.id()].contains(&added));
                assert!(!edited.patterns[edited.clips[0][0] as usize].contains(&added));
                ui.input(&host, primary('Z'));
                assert!(ui.song == split);
                ui.input(&host, primary('Z'));
                assert!(ui.song == linked);
                ui.input(&host, primary('Z'));
                assert!(ui.song == original);
                for _ in 0..3 {
                    ui.input(&host, primary('Y'));
                }
                assert!(ui.song == edited);
                ui.input(&host, primary('S'));
                ui.input(&host, primary('N'));
                assert!(ui.song != edited);
                ui.input(&host, primary('O'));
                assert!(ui.song == edited);

                let mut player = audio::Player::new();
                assert!(ui.input(&host, Input::Down(AX + CW + 4, AY - 8, false, false)));
                assert!(ui.input(&host, Input::Up(AX + CW + 4, AY - 8)));
                ui.input(&host, Input::Key(Key::Char(' '), false, false));
                let mut block = [[0f32; 2]; 384];
                assert!(player.fill(&mut block));
                let mut offline = [[0.; 2]; 384];
                let plan = Plan::compile(&edited);
                plan.mix(plan.bar(1), &mut offline);
                let mut before = [[0.; 2]; 384];
                Plan::compile(&split).mix(plan.bar(1), &mut before);
                assert!(before != offline);
                assert!(block.iter().flatten().any(|&s| s != 0.));
                for (live, rendered) in block.iter().flatten().zip(offline.iter().flatten()) {
                    assert_eq!(*live, rendered.clamp(-1., 1.) as f32);
                }
                // Change the instrument mid-bar. After the short transition the
                // new revision must pick up precisely at the next block.
                for event in [
                    Input::Down(MX + 180, 694, false, false),
                    Input::Up(MX + 180, 694),
                    Input::Down(MX + 80, 747, false, false),
                ] {
                    assert!(ui.input(&host, event));
                }
                assert_eq!(ui.song.tracks[0].duck, 2);
                assert!(ui.song.tracks[0].sub > 70);
                assert!(player.fill(&mut block));
                let mut next = [[0.; 2]; 384];
                Plan::compile(&ui.song).mix(plan.bar(1) + 384, &mut next);
                for (live, expected) in block[96..].iter().zip(&next[96..]) {
                    assert_eq!(*live, expected.map(|v| v.clamp(-1., 1.) as f32));
                }
                ui.input(&host, Input::Key(Key::Home, false, false));
                assert!(!player.fill(&mut block));
                assert!(block.iter().flatten().all(|&s| s == 0.));

                // A backwards drag on the ruler creates the same two-bar loop.
                assert!(ui.input(&host, Input::Down(AX + CW + 5, AY - 4, false, false)));
                assert!(ui.input(&host, Input::Up(AX + 5, AY - 4)));
                assert_eq!(ui.loop_bounds(), Some((0, 2)));
                assert!(ui.input(&host, Input::Key(Key::Char('L'), false, false)));
                assert_eq!(ui.loop_bounds(), None);

                // Stamp a major chord. The three notes undo together.
                ui.input(&host, primary('N'));
                ui.draw(&host);
                assert!(ui.input(&host, Input::Down(192, 878, false, false)));
                let y = GY + 13 * GH + 4;
                assert!(ui.input(&host, Input::Down(GX + 4, y, false, false)));
                assert!(ui.input(&host, Input::Up(GX + 3 * GW + 4, y)));
                let chord = &ui.song.patterns[0];
                assert_eq!([chord[0].key, chord[1].key, chord[2].key], [60, 64, 67]);
                assert!(chord[..3].iter().all(|n| n.len == 4));
                ui.input(&host, primary('Z'));
                assert!(ui.song.patterns[0].iter().all(|n| n.len == 0));
                ui.input(&host, primary('Y'));
                for x in [488, 488, 731] {
                    assert!(ui.input(&host, Input::Down(x, 878, false, false)));
                }
                assert!(ui.input(&host, Input::Down(GX + 4, y, false, true)));
                let h = ui.song.patterns[0][0];
                assert_eq!((h.repeats, h.slide), (2, 1));
                assert_eq!(ui.song.patterns[0][1].repeats, 0);
                ui.input(&host, primary('S'));
                assert_eq!(host.project.borrow()[4], 2);
                ui.input(&host, primary('O'));
                assert_eq!(ui.song.patterns[0][0], h);
                inspect_layout(&mut ui, &host);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    // All editor interaction runs on one thread, as it does in the native hosts.
    fn inspect_layout(ui: &mut Ui, host: &Headless) {
        let click = |ui: &mut Ui, x, y| {
            ui.draw(host);
            assert!(ui.input(host, Input::Down(x, y, false, false)), "missed control at {x}, {y}");
            ui.input(host, Input::Up(x, y));
        };
        let key = |ui: &mut Ui, ch| assert!(ui.input(host, Input::Key(Key::Char(ch), false, false)));
        click(ui, 74, 24);
        for ch in ['1', '3', '8', '\r'] {
            key(ui, ch);
        }
        assert_eq!(ui.song.bpm, 138);
        click(ui, 72, 24);
        key(ui, '9');
        assert!(ui.input(host, Input::Cancel));
        assert_eq!(ui.song.bpm, 138);
        click(ui, 1172, 22);
        assert_eq!(ui.song.bpm, 112);
        click(ui, 1240, 22);
        assert_eq!(ui.song.bpm, 138);
        click(ui, 150, 524);
        assert_eq!(ui.table, Some(0));
        ui.draw(host);
        assert!(host.labels.borrow().iter().any(|s| s == "SLIDE (ST)"));
        click(ui, 240, GY + 12);
        assert_eq!(ui.table, None);
        assert_eq!(ui.low[0], 53);
        let y = AY + RH * 17;
        click(ui, 54, y + 10);
        assert!(matches!(ui.menu, Some(Menu::Instruments(17))));
        click(ui, 68, y + 36 + 3 * 28);
        assert!(ui.song.active(17));
        assert!(!ui.song.active(16));
        assert_eq!(ui.track, 17);
        assert_eq!(region(ui.song.tracks[17].sound), 3);
        click(ui, 151, y + 10);
        click(ui, 62, y + 36 + 2 * 28);
        assert_eq!(region(ui.song.tracks[17].sound), 2);
        click(ui, 1025, 26);
        assert!(matches!(ui.menu, Some(Menu::File)));
        click(ui, 1030, 135);
        assert_eq!(host.project.borrow()[4], 3);
        ui.path = wide(r"C:\sessions\été.odaw");
        assert_eq!(ui.title(), wide("été.odaw"));
        host.labels.borrow_mut().clear();
        ui.draw(host);
        assert!(host.labels.borrow().iter().any(|s| s == "été.odaw"));
        assert!(!host.labels.borrow().iter().any(|s| s.contains("OpenDAW")));
        for i in 0..TRACKS {
            let y = AY + RH * i as i32 + RH / 2;
            assert!(ui.layout.hit(148, y) == A::Picker(i));
        }
        for n in 0..16 {
            assert!(ui.layout.hit(GX + GW * n, GY) == A::Roll);
            assert!(ui.layout.hit(AX + CW * n, AY - 1) == A::Seek(n as usize));
        }
    }
    static RELEASED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    unsafe fn release(handle: usize) {
        RELEASED.fetch_or(handle, Relaxed);
    }
    extern "C" fn silent(_: &[u32; 9]) -> *const Processor {
        static API: std::sync::OnceLock<Processor> = std::sync::OnceLock::new();
        API.get_or_init(Processor::silent)
    }
    extern "C" fn broken(_: &[u32; 9]) -> *const Processor {
        static API: std::sync::OnceLock<Processor> = std::sync::OnceLock::new();
        API.get_or_init(Processor::invalid)
    }
    #[test]
    fn live_processor_replacement_preserves_position_and_history() {
        let _device = DEVICE.lock().unwrap();
        std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(|| {
                let host = Headless::default();
                let mut ui = Ui::new();
                let mut player = audio::Player::new();
                let mut out = [[0f32; 2]; 384];
                ui.commit(Edit::one(Op::Bpm(140))).unwrap();
                let song = ui.song;
                let plan = Plan::compile(&song);
                ui.looping = Looping::Selected;
                ui.sync_loop();
                audio::seek(0);
                audio::PLAY.store(true, Relaxed);
                assert!(player.fill(&mut out));
                let command = |ch, shift| Input::Key(Key::Char(ch), true, shift);
                assert!(ui.input(&host, command('R', false)));
                assert!(ui.engines.external());
                assert!(player.fill(&mut out));
                let mut expected = [[0.; 2]; 384];
                plan.mix(384, &mut expected);
                for i in 0..384 {
                    let gain = 1. - ((i + 1) as f64 / 96.).min(1.);
                    for c in 0..2 {
                        assert!((out[i][c] as f64 - expected[i][c] * gain).abs() < 1e-6);
                    }
                }
                // The incompatible module and a non-finite preview never go live.
                assert!(unsafe { Module::bind(2, None, release) }.is_err());
                let bad = unsafe { Module::bind(4, Some(broken), release) }.unwrap();
                assert!(ui.engines.switch(&ui.song, Some(bad)).is_err());
                assert_eq!(RELEASED.load(Relaxed), 6);
                assert!(ui.input(&host, command('E', false)));
                assert!(host.project.borrow()[58..].iter().all(|b| *b == 0));
                assert!(player.fill(&mut out));
                assert_eq!(out, [[0.; 2]; 384]);
                assert!(ui.input(&host, command('R', true)));
                ui.engines.collect();
                assert_eq!(RELEASED.load(Relaxed), 6);
                assert!(player.fill(&mut out));
                ui.engines.collect();
                assert_eq!(RELEASED.load(Relaxed), 7);
                expected.fill([0.; 2]);
                plan.mix(3 * 384, &mut expected);
                for i in 96..384 {
                    assert_eq!(out[i], expected[i].map(|x| x as f32));
                }
                assert!(ui.song == song);
                assert_eq!(ui.loop_bounds(), Some((0, 1)));
                assert!(ui.input(&host, command('Z', false)));
                assert_eq!(ui.song.bpm, 112);
                // A held audition changes engines without restarting the preview.
                audio::PLAY.store(false, Relaxed);
                audio::audition(song.tracks[0], 60, 100);
                assert!(player.fill(&mut out));
                assert!(out.iter().flatten().any(|x| x.abs() > 0.0001));
                assert!(ui.input(&host, command('R', false)));
                assert!(player.fill(&mut out));
                assert_eq!(out[96..], [[0.; 2]; 288]);
                assert!(ui.input(&host, command('R', true)));
                assert!(player.fill(&mut out));
                assert!(out[96..].iter().flatten().any(|x| x.abs() > 0.0001));
                ui.engines.collect();
                audio::focus(None);
                audio::seek(0);
                assert!(!player.fill(&mut out));
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
