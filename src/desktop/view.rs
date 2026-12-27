//! Both matrices use the same sixteen columns. Every control registers its drawn bounds.
use super::*;

pub const W: i32 = 1280;
pub const HGT: i32 = 928;
pub const AX: i32 = 224;
pub const CW: i32 = 48;
pub const AY: i32 = 112;
pub const RH: i32 = 22;
pub const GX: i32 = AX;
pub const GW: i32 = CW;
const RIGHT: i32 = AX + 16 * CW;
const SPLIT: i32 = AY + TRACKS as i32 * RH;
pub const GY: i32 = SPLIT + 60;
pub const GH: i32 = 15;
pub const VY: i32 = GY + 16 * GH + 16;
pub const VH: i32 = 32;
pub const MAP: usize = 248;
pub const MX: i32 = RIGHT + 20;
pub const MY: i32 = 168;
pub const TABLE_ROWS: usize = 12;
// Recessed canvas, raised controls and a single cool selection color.
// Keep the large surfaces close in luminance, with brighter ink only on details.
const CANVAS: u32 = 0x15181c;
const BG: u32 = 0x1b1e23;
const BAND: u32 = 0x21252b;
const CONTROL: u32 = 0x292e35;
const LINE: u32 = 0x30353d;
const RULE: u32 = 0x46505c;
const HEADER: u32 = 0x101215;
const INK: u32 = 0xc5ccd4;
const SUB: u32 = 0x9ba6b2;
const MUTED: u32 = 0x78838f;
const BLUE: u32 = 0x315476;
const SELECT: u32 = 0x203349;
const ACCENT: u32 = 0x94b7d9;
const CURSOR: u32 = 0xa8c7e8;
const DATA: u32 = 0x597ea4;
const ON_BLUE: u32 = 0xd3e1ed;
const NAMES: [&str; 9] = ["Pad", "Lead", "Bell", "Bass", "Keys", "Pluck", "Kick", "Snare", "Hats"];
const PITCH: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub fn region(s: manifold::Sound) -> usize {
    manifold::CENTERS
        .iter()
        .enumerate()
        .min_by_key(|(_, c)| (s.x as i32 - c.0 as i32).pow(2) + (s.y as i32 - c.1 as i32).pow(2))
        .unwrap()
        .0
}

// Equally spaced contours of the strongest timbral contribution.
pub fn map_pixels() -> [u32; MAP * MAP] {
    let mut above = [0; MAP];
    let mut left = 0;
    core::array::from_fn(|i| {
        let scale = 1000. / (MAP - 1) as f64;
        let x = i % MAP;
        let y = i / MAP;
        let weights = manifold::field(x as f64 * scale, y as f64 * scale);
        let level = (weights.into_iter().fold(0., f64::max) * 10.) as u32;
        let contour = (x > 0 && left != level) || (y > 0 && above[x] != level);
        above[x] = level;
        left = level;
        if x % 62 == 0 || y % 62 == 0 {
            0x35414e
        } else if contour {
            0x303e4c
        } else {
            0x161b21 + level * 0x010102
        }
    })
}

struct Label {
    data: [u8; 112],
    n: usize,
}
impl core::fmt::Write for Label {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.n + s.len();
        self.data[self.n..end].copy_from_slice(s.as_bytes());
        self.n = end;
        Ok(())
    }
}
// A borrowed, streaming display list. Text can reference a stack label and pixels
// can reference the manifold table. Hosts consume each command before returning.
pub enum Draw<'a> {
    Rect(i32, i32, i32, i32, u32),
    Text(i32, i32, &'a str, usize, u32),
    Field(i32, i32, i32, &'a [u32; MAP * MAP]),
}
pub trait Canvas {
    fn submit(&self, command: Draw<'_>);
    fn rect(&self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        if w > 0 && h > 0 {
            self.submit(Draw::Rect(x, y, w, h, c));
        }
    }
    fn text(&self, x: i32, y: i32, s: &str, size: usize, c: u32) {
        self.submit(Draw::Text(x, y, s, size, c));
    }
    fn field(&self, x: i32, y: i32, size: i32, data: &[u32; MAP * MAP]) {
        self.submit(Draw::Field(x, y, size, data));
    }
    fn outline(&self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        self.rect(x, y, w, 1, c);
        self.rect(x, y + h - 1, w, 1, c);
        self.rect(x, y, 1, h, c);
        self.rect(x + w - 1, y, 1, h, c);
    }
    fn label(&self, x: i32, y: i32, a: core::fmt::Arguments, size: usize, c: u32) {
        let mut text = Label { data: [0; 112], n: 0 };
        core::fmt::write(&mut text, a).unwrap();
        self.text(x, y, core::str::from_utf8(&text.data[..text.n]).unwrap(), size, c);
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    None,
    Play,
    Stop,
    Loop,
    Quality(i32),
    Invert,
    Repeats(i32),
    Slide(i8),
    ResetBrush,
    Duck,
    New,
    Open,
    Save,
    SaveAs,
    Export,
    LoadEngine,
    Builtin,
    Undo,
    Redo,
    Tempo(i32),
    Bar(i32),
    Duplicate,
    Page(i32),
    Seek(usize),
    Select(usize),
    Mute(usize),
    Solo(usize),
    Picker(usize),
    Patch(usize, usize),
    TypeTempo,
    File,
    Display(bool),
    Rows(i32),
    Reveal(usize),
    Pattern(usize),
    Fork,
    Clear,
    Octave(i32),
    Preview,
    Tone,
    Slider(usize),
    Clip,
    Roll,
    Velocity,
    Key,
    Layer(bool),
    Interval(i8),
}
use Action as A;
#[derive(Clone, Copy)]
pub struct Area(i32, i32, i32, i32, Action);
pub struct Layout {
    items: [Area; 192],
    len: usize,
}
impl Layout {
    pub fn new() -> Self {
        Self { items: [Area(0, 0, 0, 0, A::None); 192], len: 0 }
    }
    fn add(&mut self, x: i32, y: i32, w: i32, h: i32, a: Action) {
        self.items[self.len] = Area(x, y, x + w, y + h, a);
        self.len += 1;
    }
    pub fn hit(&self, x: i32, y: i32) -> Action {
        self.items[..self.len]
            .iter()
            .rev()
            .find(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3)
            .map_or(A::None, |r| r.4)
    }
    fn button(
        &mut self,
        c: &impl Canvas,
        x: i32,
        y: i32,
        w: i32,
        label: &str,
        action: Action,
        selected: bool,
    ) {
        c.rect(x, y, w, 26, if selected { BLUE } else { CONTROL });
        if !selected {
            c.outline(x, y, w, 26, LINE);
        }
        c.text(x + (w - label.len() as i32 * 7) / 2, y + 5, label, 1, if selected { ON_BLUE } else { INK });
        self.add(x, y, w, 26, action);
    }

    fn header(
        &mut self,
        c: &impl Canvas,
        title: &[u16],
        bpm: u16,
        entry: Option<u16>,
        playing: bool,
        step: usize,
        looping: bool,
    ) {
        c.rect(0, 0, W, 56, HEADER);
        c.rect(0, 0, AX, 56, BG);
        c.text(16, 20, "BPM", 0, SUB);
        if let Some(n) = entry {
            c.rect(55, 10, 62, 36, SELECT);
            if n != 0 {
                c.label(61, 14, format_args!("{}", n), 3, INK);
            }
            let digits = if n == 0 {
                0
            } else if n < 10 {
                1
            } else if n < 100 {
                2
            } else {
                3
            };
            c.rect(62 + digits * 14, 17, 2, 22, CURSOR);
        } else {
            c.label(61, 14, format_args!("{:3}", bpm), 3, ON_BLUE);
        }
        self.add(50, 4, 72, 48, A::TypeTempo);
        for (x, d) in [(136, -1), (176, 1)] {
            c.rect(x, 12, 32, 32, CONTROL);
            c.rect(x + 10, 27, 12, 2, ON_BLUE);
            if d > 0 {
                c.rect(x + 15, 22, 2, 12, ON_BLUE);
            }
            self.add(x, 12, 32, 32, A::Tempo(d));
        }
        c.rect(AX, 0, 56, 56, BLUE);
        if playing {
            for dx in [21, 31] {
                c.rect(AX + dx, 20, 4, 16, ON_BLUE);
            }
        } else {
            for i in 0..14 {
                let dy = i * 8 / 14;
                c.rect(AX + 22 + i, 19 + dy, 1, 18 - dy * 2, ON_BLUE);
            }
        }
        self.add(AX, 0, 56, 56, A::Play);
        c.rect(300, 21, 14, 14, ON_BLUE);
        self.add(280, 0, 54, 56, A::Stop);
        if looping {
            c.rect(334, 0, 70, 56, SELECT);
            c.rect(334, 53, 70, 3, ACCENT);
        }
        c.text(354, 19, "Loop", 1, ON_BLUE);
        self.add(334, 0, 70, 56, A::Loop);
        for x in [404, 612, RIGHT] {
            c.rect(x, 0, 1, 56, LINE);
        }
        for (x, label) in [(424, "BAR"), (498, "BEAT"), (560, "1/16")] {
            c.text(x, 5, label, 0, SUB);
        }
        c.label(424, 21, format_args!("{:03}", step / STEPS + 1), 3, ON_BLUE);
        c.label(498, 21, format_args!("{}", step % STEPS / 4 + 1), 3, ON_BLUE);
        c.label(560, 21, format_args!("{}", step % STEPS + 1), 3, ON_BLUE);
        // The native title keeps the full name. Clip by character here and
        // reserve two cells for non-ASCII characters to protect adjacent controls.
        let mut name = Label { data: [0; 112], n: 0 };
        use core::fmt::Write;
        let mut width = 0;
        for ch in char::decode_utf16(title.iter().copied().take_while(|&c| c != 0)) {
            let ch = ch.unwrap_or(char::REPLACEMENT_CHARACTER);
            width += if ch.is_ascii() { 1 } else { 2 };
            if width > 40 {
                name.write_str("...").unwrap();
                break;
            }
            name.write_char(ch).unwrap();
        }
        c.text(632, 20, core::str::from_utf8(&name.data[..name.n]).unwrap(), 0, ON_BLUE);
        for (x, label, a) in [
            (RIGHT, "File", A::File),
            (1064, "Save", A::Save),
            (1136, "Undo", A::Undo),
            (1208, "Redo", A::Redo),
        ] {
            c.text(x + 18, 19, label, 1, ON_BLUE);
            self.add(x, 0, 72, 56, a);
        }
        for i in 0..4 {
            c.rect(1041 + i, 26 + i, 7 - i * 2, 1, ON_BLUE);
        }
    }

    fn tracks(
        &mut self,
        c: &impl Canvas,
        s: &Song,
        track: usize,
        bar: usize,
        page: usize,
        step: usize,
        playing: bool,
        range: Option<(usize, usize)>,
    ) {
        c.rect(0, 56, RIGHT, 36, BG);
        c.text(14, 64, "Arrangement", 2, INK);
        let n = (0..TRACKS).filter(|&i| s.active(i)).count();
        c.label(144, 66, format_args!("{:02} / {}", n, TRACKS), 0, SUB);
        self.button(c, AX, 61, 28, "-", A::Bar(-1), false);
        c.label(264, 66, format_args!("{:3} bar{}", s.bars, if s.bars == 1 { "" } else { "s" }), 0, INK);
        self.button(c, 332, 61, 28, "+", A::Bar(1), false);
        self.button(c, 372, 61, 114, "Duplicate bar", A::Duplicate, false);
        if let Some((start, end)) = range {
            c.label(514, 66, format_args!("Loop  {:03} - {:03}", start + 1, end), 0, ACCENT);
        }
        self.button(c, 832, 61, 28, "<", A::Page(-1), false);
        c.label(874, 66, format_args!("{:03} - {:03}", page + 1, page + 16), 0, INK);
        self.button(c, 952, 61, 28, ">", A::Page(1), false);
        c.rect(0, 92, RIGHT, 20, BAND);
        for (x, label) in [(14, "#"), (50, "INSTRUMENT"), (178, "M"), (206, "S")] {
            c.text(x, 94, label, 0, SUB);
        }
        for j in 0..16 {
            let x = AX + CW * j as i32;
            let pos = page + j;
            let in_loop = range.is_some_and(|(a, b)| (a..b).contains(&pos));
            if in_loop || pos == bar {
                c.rect(x, 92, CW, 20, SELECT);
                c.rect(x, 110, CW, 2, DATA);
            }
            c.label(
                x + 12,
                94,
                format_args!("{:03}", pos + 1),
                0,
                if in_loop || pos == bar { ACCENT } else { SUB },
            );
            self.add(x, 92, CW, 20, A::Seek(pos));
        }
        for i in 0..TRACKS {
            let y = AY + i as i32 * RH;
            let tr = s.tracks[i];
            let active = s.active(i);
            let selected = i == track;
            c.rect(
                0,
                y,
                RIGHT,
                RH,
                if selected {
                    SELECT
                } else if active {
                    BG
                } else {
                    CANVAS
                },
            );
            if selected {
                c.rect(0, y, 4, RH, ACCENT);
            }
            c.label(
                12,
                y + 3,
                format_args!("{:02}", i + 1),
                0,
                if selected {
                    ACCENT
                } else if active {
                    INK
                } else {
                    MUTED
                },
            );
            if active {
                c.text(50, y + 2, NAMES[region(tr.sound)], 1, if selected { ACCENT } else { INK });
                if tr.layer.level > 0 {
                    c.text(110, y + 3, "+1", 0, SUB);
                }
                self.add(0, y, 136, RH, A::Select(i));
                for k in 0..4 {
                    c.rect(148 + k, y + 9 + k, 7 - k * 2, 1, SUB);
                }
                self.add(136, y, 32, RH, A::Picker(i));
                for (x, on, name, a) in [(168, tr.mute, "M", A::Mute(i)), (196, tr.solo, "S", A::Solo(i))] {
                    if on {
                        c.rect(x, y, 28, RH - 1, if tr.mute && x == 168 { 0x504449 } else { BLUE });
                    }
                    c.text(x + 10, y + 3, name, 0, if on { ON_BLUE } else { SUB });
                    self.add(x, y, 28, RH, a);
                }
                self.add(AX, y, 16 * CW, RH, A::Clip);
            } else {
                c.text(50, y + 3, "+", 0, MUTED);
                self.add(0, y, AX, RH, A::Picker(i));
            }
            c.rect(0, y + RH - 1, RIGHT, 1, LINE);
            for j in 0..16 {
                let x = AX + j as i32 * CW;
                let pos = page + j;
                let p = s.clips[i][pos];
                let chosen = pos == bar && selected;
                if pos >= s.bars as usize {
                    c.rect(x, y, CW, RH - 1, if selected { 0x1a2734 } else { 0x121519 });
                }
                if p != EMPTY {
                    let bank = p as usize / BANK;
                    let letter = (b'A' + p % BANK as u8) as char;
                    let ink = if chosen {
                        ON_BLUE
                    } else if tr.mute {
                        MUTED
                    } else if selected {
                        ACCENT
                    } else {
                        INK
                    };
                    c.rect(
                        x + 1,
                        y,
                        CW - 1,
                        RH - 1,
                        if chosen {
                            0x406389
                        } else if selected {
                            0x273f58
                        } else if tr.mute {
                            BG
                        } else {
                            0x333a43
                        },
                    );
                    if bank == i {
                        c.label(x + 5, y + 1, format_args!("{}", letter), 0, ink);
                    } else {
                        c.label(x + 5, y + 1, format_args!("{:02}{}", bank + 1, letter), 0, ink);
                    }
                    // Three pixels per step, independent of the label's length.
                    for h in s.patterns[p as usize].iter().filter(|n| n.len > 0) {
                        let hx = x + h.step as i32 * CW / 16;
                        let width = h.len as i32 * CW / 16;
                        c.rect(hx + 1, y + 19 - h.velocity as i32 * 4 / 127, width - 1, 2, ink);
                    }
                } else if chosen {
                    c.outline(x + 1, y, CW - 1, RH - 1, ACCENT);
                }
            }
        }
        for x in [38, 168, 196] {
            c.rect(x, 92, 1, SPLIT - 92, LINE);
        }
        for j in 0..16 {
            c.rect(AX + CW * j, 92, 1, SPLIT - 92, if j % 4 == 0 { RULE } else { LINE });
        }
        if playing && (page..page + 16).contains(&(step / STEPS)) {
            let x = AX + (step - page * STEPS) as i32 * CW / 16;
            c.rect(x, AY, 2, SPLIT - AY, CURSOR);
            c.rect(x + 2, AY, 1, SPLIT - AY, HEADER);
        }
        c.rect(0, SPLIT - 1, RIGHT, 1, RULE);
    }

    fn pattern_header(&mut self, c: &impl Canvas, s: &Song, track: usize, id: usize, table: bool) {
        c.rect(0, SPLIT, RIGHT, 38, BG);
        for (x, label, on) in [(0, "Piano roll", !table), (112, "Events", table)] {
            if on {
                c.rect(x, SPLIT, 112, 38, CONTROL);
                c.rect(x, SPLIT + 35, 112, 3, DATA);
            }
            c.text(x + 20, SPLIT + 10, label, 1, if on { ACCENT } else { SUB });
            self.add(x, SPLIT, 112, 38, A::Display(x != 0));
        }
        for i in 0..BANK {
            let p = track * BANK + i;
            let x = GX + 36 * i as i32;
            let occupied = s.patterns[p].iter().any(|h| h.len > 0);
            c.rect(x, SPLIT + 6, 35, 26, if id == p { BLUE } else { CONTROL });
            c.label(
                x + 13,
                SPLIT + 11,
                format_args!("{}", (b'A' + i as u8) as char),
                0,
                if id == p {
                    ON_BLUE
                } else if occupied {
                    INK
                } else {
                    MUTED
                },
            );
            if occupied && id != p {
                c.rect(x + 8, SPLIT + 29, 19, 2, ACCENT);
            }
            self.add(x, SPLIT + 6, 36, 26, A::Pattern(p));
        }
        self.button(c, 528, SPLIT + 6, 108, "Make unique", A::Fork, false);
        self.button(c, 640, SPLIT + 6, 64, "Clear", A::Clear, false);
        if !table {
            self.button(c, 808, SPLIT + 6, 84, "Octave -", A::Octave(-12), false);
            self.button(c, 896, SPLIT + 6, 84, "Octave +", A::Octave(12), false);
        }
    }

    fn events(&mut self, c: &impl Canvas, pattern: &Pattern, page: usize, play: Option<usize>) {
        let mut slots: [usize; POLY] = core::array::from_fn(|i| i);
        slots.sort_unstable_by_key(|&i| {
            let n = pattern[i];
            (n.len == 0, n.step, n.key)
        });
        let count = pattern.iter().filter(|h| h.len > 0).count();
        let last = count.saturating_sub(1) / TABLE_ROWS;
        let page = page.min(last);
        c.rect(0, GY - 22, RIGHT, 22, BAND);
        let columns = [14, 112, 224, 320, 416, 560, 704, 848];
        for (x, name) in columns.into_iter().zip([
            "NOTE",
            "STEP",
            "PITCH",
            "MIDI",
            "GATE (1/16)",
            "VELOCITY",
            "ATTACKS",
            "SLIDE (ST)",
        ]) {
            c.text(x, GY - 19, name, 0, SUB);
        }
        for row in 0..TABLE_ROWS {
            let y = GY + row as i32 * 24;
            let n = page * TABLE_ROWS + row;
            c.rect(0, y + 23, RIGHT, 1, LINE);
            if n >= count {
                continue;
            }
            let slot = slots[n];
            let h = pattern[slot];
            let on = play.is_some_and(|s| (h.step as usize..(h.step + h.len) as usize).contains(&s));
            if on {
                c.rect(0, y, RIGHT, 23, SELECT);
            }
            let ink = if on { ACCENT } else { INK };
            for (i, v) in [
                (0, slot + 1),
                (1, h.step as usize + 1),
                (3, h.key as usize),
                (4, h.len as usize),
                (5, h.velocity as usize),
                (6, h.repeats as usize + 1),
            ] {
                c.label(columns[i], y + 4, format_args!("{:3}", v), 0, ink);
            }
            c.label(
                columns[2],
                y + 4,
                format_args!("{}{}", PITCH[h.key as usize % 12], h.key as i32 / 12 - 1),
                0,
                ink,
            );
            c.label(columns[7], y + 4, format_args!("{:+3}", h.slide), 0, ink);
            self.add(0, y, RIGHT, 24, A::Reveal(slot));
        }
        for x in columns.iter().skip(1) {
            c.rect(x - 12, GY - 22, 1, 310, LINE);
        }
        c.label(14, 875, format_args!("{} event{}", count, if count == 1 { "" } else { "s" }), 0, SUB);
        self.button(c, 832, 868, 28, "<", A::Rows(-1), false);
        c.label(880, 874, format_args!("{} / {}", page + 1, last + 1), 0, INK);
        self.button(c, 952, 868, 28, ">", A::Rows(1), false);
    }

    fn roll(&mut self, c: &impl Canvas, pattern: &Pattern, low: u8, play: Option<usize>, brush: Brush) {
        c.rect(0, GY - 22, RIGHT, 22, BAND);
        c.text(14, GY - 19, "PITCH", 0, SUB);
        c.text(90, GY - 19, "MIDI", 0, SUB);
        c.text(161, GY - 19, "KEY", 0, SUB);
        let high = low + 15;
        for row in 0..16 {
            let y = GY + row * GH;
            let key = high - row as u8;
            let black = matches!(key % 12, 1 | 3 | 6 | 8 | 10);
            let active = pattern.iter().any(|h| h.len > 0 && h.key == key);
            let ink = if active { ACCENT } else { SUB };
            c.rect(0, y, RIGHT, GH, if black { CANVAS } else { BG });
            c.rect(0, y + GH - 1, RIGHT, 1, if key % 12 == 0 { RULE } else { 0x272d34 });
            c.label(14, y, format_args!("{}{}", PITCH[key as usize % 12], key as i32 / 12 - 1), 0, ink);
            c.label(90, y, format_args!("{:3}", key), 0, ink);
            c.rect(150, y, 74, GH - 1, 0x333b44);
            if black {
                c.rect(150, y, 46, GH - 1, HEADER);
            }
            c.rect(150, y + GH - 1, 74, 1, RULE);
        }
        self.add(0, GY, GX, 16 * GH, A::Key);
        self.add(GX, GY, 16 * GW, 16 * GH, A::Roll);
        c.rect(0, VY - 16, RIGHT, VH + 16, BG);
        c.text(14, VY - 4, "Velocity", 1, INK);
        c.text(14, VY + 13, "1 - 127", 0, SUB);
        let mut velocities = [(128u8, 0u8); STEPS];
        for n in pattern.iter().filter(|n| n.len != 0) {
            let limits = &mut velocities[n.step as usize];
            limits.0 = limits.0.min(n.velocity);
            limits.1 = limits.1.max(n.velocity);
        }
        for (i, (lo, hi)) in velocities.into_iter().enumerate() {
            let x = GX + GW * i as i32;
            if play == Some(i) {
                c.rect(x, GY - 22, GW, 22, SELECT);
            }
            c.label(
                x + 15,
                GY - 19,
                format_args!("{:02}", i + 1),
                0,
                if play == Some(i) { ACCENT } else { INK },
            );
            c.rect(x, GY - 22, 1, VY + VH - GY + 22, if i % 4 == 0 { RULE } else { LINE });
            if hi != 0 {
                c.label(x + 12, VY - 16, format_args!("{:3}", hi), 0, ACCENT);
                let height = (hi as i32 * VH / 127).max(1);
                c.rect(x + 18, VY + VH - height, 12, height, DATA);
                if lo != hi {
                    c.rect(x + 15, VY + VH - (lo as i32 * VH / 127).max(1), 18, 1, INK);
                }
            }
        }
        for n in pattern {
            if n.len == 0 || !(low..=high).contains(&n.key) {
                continue;
            }
            let x = GX + n.step as i32 * GW;
            let y = GY + (high - n.key) as i32 * GH;
            let w = GW * n.len as i32 - 2;
            c.rect(x + 1, y + 1, w, GH - 2, if n.velocity < 64 { 0x405c78 } else { DATA });
            c.rect(x + w - 3, y + 4, 1, GH - 8, HEADER);
            for attack in 1..=n.repeats {
                let dx = n.len as i32 * GW * attack as i32 / (n.repeats as i32 + 1);
                c.rect(x + dx, y + 1, 1, GH - 2, HEADER);
            }
            if n.slide != 0 {
                let count = n.repeats as i32 + 1;
                let target = (n.key as i32 + n.slide as i32).clamp(0, 127);
                for pulse in 0..count {
                    let left = x + 2 + w * (2 * pulse + 1) / (2 * count);
                    let right = x + 2 + w * (pulse + 1) / count;
                    let mut last = y + GH / 2;
                    for dx in (0..right - left).step_by(3) {
                        let u = (dx + 3).min(right - left) as f64 / (right - left) as f64;
                        let bend = (target - n.key as i32) * GH;
                        let py = y + GH / 2 - (bend as f64 * u * u * (3. - 2. * u)) as i32;
                        let top = last.min(py).max(GY);
                        let bottom = (last.max(py) + 2).min(GY + 16 * GH);
                        c.rect(
                            left + dx,
                            top,
                            3,
                            bottom - top,
                            if (y..y + GH).contains(&py) { HEADER } else { ACCENT },
                        );
                        last = py;
                    }
                }
                let label_width = if n.slide.abs() < 10 { 20 } else { 28 };
                if w / count >= 2 * label_width {
                    c.rect(x + 1, y + 1, label_width, GH - 2, SELECT);
                    c.label(x + 3, y, format_args!("{:+}", n.slide), 0, ON_BLUE);
                }
            }
        }
        self.add(GX, VY, 16 * GW, VH, A::Velocity);
        if let Some(pos) = play {
            c.rect(GX + pos as i32 * GW, GY, 2, VY + VH - GY, CURSOR);
        }
        c.rect(0, 856, RIGHT, 44, BAND);
        c.text(14, 870, "Voicing", 1, INK);
        self.button(c, 84, 865, 28, "<", A::Quality(-1), false);
        c.text(124, 870, CHORDS[brush.quality].0, 1, ACCENT);
        self.button(c, 184, 865, 28, ">", A::Quality(1), false);
        self.button(
            c,
            224,
            865,
            86,
            ["Root", "Inv 1", "Inv 2", "Inv 3"][brush.inversion],
            A::Invert,
            brush.inversion > 0,
        );
        c.text(354, 870, "Roll", 1, INK);
        self.button(c, 400, 865, 28, "-", A::Repeats(-1), false);
        c.label(445, 870, format_args!("{}x", brush.repeats + 1), 0, ACCENT);
        self.button(c, 478, 865, 28, "+", A::Repeats(1), false);
        c.text(554, 870, "Slide", 1, INK);
        self.button(c, 608, 865, 28, "-", A::Slide(-1), false);
        c.label(654, 870, format_args!("{:+} st", brush.slide), 0, ACCENT);
        self.button(c, 720, 865, 28, "+", A::Slide(1), false);
        self.button(c, 896, 865, 84, "Reset", A::ResetBrush, false);
    }
    fn instrument(&mut self, c: &impl Canvas, track: usize, s: &Song, layer: bool, map: &[u32; MAP * MAP]) {
        let t = s.tracks[track];
        let patch = if layer { t.layer } else { t.sound };
        let size = MAP as i32;
        c.rect(RIGHT, 56, W - RIGHT, 844, BG);
        c.label(MX, 64, format_args!("Instrument   {:02}", track + 1), 2, INK);
        c.text(1190, 65, NAMES[region(patch)], 1, ACCENT);
        self.button(c, MX, 102, 122, "Main", A::Layer(false), !layer);
        self.button(
            c,
            MX + 126,
            102,
            122,
            if t.layer.level == 0 { "+ Layer" } else { "Layer 2" },
            A::Layer(true),
            layer,
        );
        c.label(MX, 141, format_args!("X  {:04}", patch.x), 0, INK);
        c.label(MX + 126, 141, format_args!("Y  {:04}", patch.y), 0, INK);
        c.field(MX, MY, size, map);
        c.outline(MX - 1, MY - 1, size + 2, size + 2, RULE);
        let pos = |v: u16| (v as i32 * (size - 1) + 500) / 1000;
        let (x, y) = (MX + pos(patch.x), MY + pos(patch.y));
        c.rect(x, MY, 1, size, DATA);
        c.rect(MX, y, size, 1, DATA);
        for (cx, cy) in manifold::CENTERS {
            let (u, v) = (MX + pos(cx), MY + pos(cy));
            c.rect(u - 2, v - 2, 5, 5, SUB);
        }
        for (i, (cx, cy)) in manifold::CENTERS.into_iter().enumerate() {
            let (u, v) = (MX + pos(cx), MY + pos(cy));
            let dx = (NAMES[i].len() as i32 * 7) / 2;
            c.rect(u - dx - 2, v + 7, 2 * dx + 5, 16, BG);
            c.text(u - dx, v + 7, NAMES[i], 0, INK);
        }
        c.rect(x - 5, y - 5, 11, 11, HEADER);
        c.rect(x - 3, y - 3, 7, 7, ACCENT);
        self.add(MX, MY, size, size, A::Tone);
        for (i, (label, value, pct)) in [
            ("Tone", patch.tone as i32, patch.tone as i32),
            ("Decay", patch.decay as i32, patch.decay as i32),
            ("Pan", patch.pan as i32, (patch.pan as i32 + 100) / 2),
            ("Level", patch.level as i32, patch.level as i32),
            ("Sub blend", t.sub as i32, t.sub as i32),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 440 + i as i32 * 56;
            c.text(MX, y, label, 1, INK);
            c.label(MX + 211, y, format_args!("{:4}", value), 0, ACCENT);
            let dx = (size - 1) * pct / 100;
            for k in 0..=4 {
                c.rect(MX + k * (size - 1) / 4, y + 26, 1, 9, RULE);
            }
            c.rect(MX, y + 29, size, 3, LINE);
            let zero = if i == 2 { (size - 1) / 2 } else { 0 };
            c.rect(MX + zero.min(dx), y + 29, (zero - dx).abs(), 3, DATA);
            c.rect(MX + dx - 2, y + 23, 5, 15, ACCENT);
            self.add(MX - 3, y + 18, size + 6, 26, A::Slider(i));
        }
        c.rect(MX, 721, size, 1, LINE);
        c.text(MX, 739, "Duck from", 1, INK);
        if t.duck == 0 {
            c.text(MX + 128, 739, "Off", 1, ACCENT);
        } else {
            c.label(
                MX + 128,
                739,
                format_args!("{:02}  {}", t.duck, NAMES[region(s.tracks[t.duck as usize - 1].sound)]),
                0,
                ACCENT,
            );
        }
        c.text(MX + 235, 739, ">", 1, SUB);
        self.add(MX, 728, size, 38, A::Duck);
        c.rect(MX, 773, size, 1, LINE);
        c.text(MX, 792, "Layer pitch", 1, if layer { INK } else { MUTED });
        if layer {
            self.button(c, MX + 108, 787, 28, "-", A::Interval(-1), false);
            self.button(c, MX + 220, 787, 28, "+", A::Interval(1), false);
        }
        c.label(MX + 149, 792, format_args!("{:+3} st", t.interval), 0, if layer { ACCENT } else { MUTED });
        self.button(c, MX, 852, size, "Audition", A::Preview, false);
        c.rect(RIGHT, 56, 1, 844, RULE);
    }

    fn popup(&mut self, c: &impl Canvas, menu: Menu) {
        self.len = 0;
        match menu {
            Menu::File => {
                let x = RIGHT;
                c.rect(x, 56, 202, 228, CONTROL);
                c.outline(x, 56, 202, 228, RULE);
                for (i, (label, action)) in [
                    ("New", A::New),
                    ("Open...", A::Open),
                    ("Save", A::Save),
                    ("Save as...", A::SaveAs),
                    ("Export WAV...", A::Export),
                    ("Load engine...", A::LoadEngine),
                    ("Use built-in engine", A::Builtin),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 58 + i as i32 * 32;
                    c.text(x + 14, y + 7, label, 1, INK);
                    self.add(x + 1, y, 200, 32, action);
                }
            }
            Menu::Instruments(index) => {
                let y = AY + RH * index as i32;
                c.rect(38, y, 130, 26, BLUE);
                c.text(49, y + 5, "Instrument", 1, ON_BLUE);
                c.rect(38, y + 26, 130, 254, CONTROL);
                c.outline(38, y + 26, 130, 254, BLUE);
                for (i, label) in NAMES.into_iter().enumerate() {
                    let top = y + 27 + i as i32 * 28;
                    c.text(49, top + 5, label, 1, INK);
                    self.add(39, top, 128, 28, A::Patch(index, i));
                }
            }
        }
    }
}

impl Ui {
    pub fn draw(&mut self, c: &impl Canvas) {
        let s = self.draft.as_ref().unwrap_or(&self.song);
        let id = self.id();
        let pattern = &s.patterns[id];
        let playing = audio::PLAY.load(Relaxed);
        let step = (audio::STEP.load(Relaxed) as usize).min(s.bars as usize * STEPS - 1);
        let range = self.loop_bounds();
        let play = (playing && s.clips[self.track][step / STEPS] == id as u8).then_some(step % STEPS);
        let title = self.title();
        let l = &mut self.layout;
        l.len = 0;
        c.rect(0, 0, W, HGT, CANVAS);
        l.header(c, &title, s.bpm, self.bpm_entry, playing, step, range.is_some());
        l.tracks(c, s, self.track, self.bar, self.page * 16, step, playing, range);
        l.pattern_header(c, s, self.track, id, self.table.is_some());
        if let Some(page) = self.table {
            l.events(c, pattern, page, play);
        } else {
            l.roll(c, pattern, self.low[self.track], play, self.brushes[self.track]);
        }
        l.instrument(c, self.track, s, self.layer[self.track], &self.map);
        c.rect(0, 900, W, 1, RULE);
        let uses = s.clips.iter().flatten().filter(|&&p| p == id as u8).count();
        c.label(
            14,
            906,
            format_args!(
                "Track {:02}    Bar {:03}    Pattern {:02}{}    Notes {:02}    Uses {:02}",
                self.track + 1,
                self.bar + 1,
                id / BANK + 1,
                (b'A' + (id % BANK) as u8) as char,
                pattern.iter().filter(|h| h.len > 0).count(),
                uses
            ),
            0,
            INK,
        );
        if audio::FAILED.load(Relaxed) {
            c.text(480, 906, "Audio device unavailable", 0, 0xd99590);
        } else if !self.message.is_empty() {
            c.text(480, 906, self.message, 0, SUB);
        }
        if self.engines.external() {
            c.text(994, 906, "External", 0, ACCENT);
        }
        c.text(1084, 906, "4/4    48 kHz    Stereo", 0, SUB);
        if let Some(menu) = self.menu {
            l.popup(c, menu);
        }
    }
}
