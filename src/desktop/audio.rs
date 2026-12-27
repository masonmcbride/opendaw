// One renderer for every native audio device. Caller owns the sample storage.
use super::*;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
pub static PLAY: AtomicBool = AtomicBool::new(false);
pub static FAILED: AtomicBool = AtomicBool::new(false);
pub static ACTIVE_ENGINE: AtomicU32 = AtomicU32::new(0);
pub static STEP: AtomicU32 = AtomicU32::new(0);
// Publish the two half-open bar bounds together. A zero word means full song.
static FOCUS: AtomicU32 = AtomicU32::new(0);
pub fn focus(range: Option<(usize, usize)>) {
    FOCUS.store(range.map_or(0, |(a, b)| (a as u32) << 16 | b as u32), Release);
}
static SEEK: AtomicU32 = AtomicU32::new(u32::MAX);
static BUSY: AtomicBool = AtomicBool::new(false);

struct Preview {
    track: Track,
    notes: [Hit; 4],
    gate: u32,
    age: u32,
}

#[derive(Default)]
struct Updates {
    plan: Option<(Plan, u32)>,
    preview: Option<(Preview, bool)>,
}
static mut UPDATES: Updates = Updates { plan: None, preview: None };

// Never wait on the audio thread. If a plan is in transit use the last one for this block.
fn try_update(f: impl FnOnce(&mut Updates)) -> bool {
    if BUSY.compare_exchange(false, true, Acquire, Relaxed).is_err() {
        return false;
    }
    unsafe { f(&mut *(&raw mut UPDATES)) };
    BUSY.store(false, Release);
    true
}
pub fn publish(plan: &Plan, generation: u32) {
    while !try_update(|u| u.plan = Some((*plan, generation))) {
        core::hint::spin_loop();
    }
}
pub fn audition(track: Track, key: u8, velocity: u8) {
    let mut notes = [Hit::default(); 4];
    notes[0] = Hit { key, velocity, len: 1, ..Hit::default() };
    preview(track, notes, 10560, false);
}

pub fn preview(track: Track, notes: [Hit; 4], gate: u32, continuous: bool) {
    while !try_update(|u| u.preview = Some((Preview { track, notes, gate, age: 0 }, continuous))) {
        core::hint::spin_loop();
    }
}
pub fn glide(track: Track, key: u8, continuous: bool) {
    let mut notes = [Hit::default(); 4];
    notes[0] = Hit { key, velocity: 106, len: 1, ..Hit::default() };
    preview(track, notes, 10560, continuous);
}
pub fn seek(bar: usize) {
    SEEK.store(bar as u32, Release);
}

pub struct Player {
    plan: Plan,
    tr: Transport,
    preview: Option<Preview>,
    running: bool,
}
impl Player {
    pub fn new() -> Self {
        Self {
            plan: Plan::compile(&Song::initial(false)),
            tr: Transport::default(),
            preview: None,
            running: false,
        }
    }
    pub fn fill<const N: usize>(&mut self, output: &mut [[f32; 2]; N]) -> bool {
        let Self { plan, tr, preview, running } = self;
        let mut revision = None;
        try_update(|u| {
            revision = u.plan.take();
            if let Some((mut next, continuous)) = u.preview.take() {
                if let Some(old) = preview.as_ref() {
                    if continuous && old.notes[0].key == next.notes[0].key && old.age < old.gate {
                        next.age = old.age;
                    }
                }
                *preview = Some(next);
            }
        });
        let seek = SEEK.swap(u32::MAX, Acquire);
        let focus = FOCUS.load(Acquire);
        let play = PLAY.load(Relaxed);
        // A live edit can change a sustained waveform at any phase. Blend
        // 2 ms of the old continuation outside the publication lock.
        let mut prior = [[0.; 2]; 96];
        let fade = if revision.is_some() && (*running && play || preview.is_some()) && seek == u32::MAX {
            N.min(prior.len())
        } else {
            0
        };
        if let Some((next, generation)) = revision {
            if fade != 0 {
                if *running && play {
                    let mut old = *tr;
                    old.render(plan, &mut prior[..fade]);
                }
                if let Some(p) = preview.as_ref() {
                    plan.processor.audition(&p.track, &p.notes, p.age, p.gate, &mut prior[..fade]);
                }
            }
            tr.swap_plan(plan, &next);
            *plan = next;
            // The old continuation is now plain samples. No old function
            // pointer survives in an audition, so the UI may unload that module.
            ACTIVE_ENGINE.store(generation, Release);
        }
        *running = play;
        tr.position(
            plan,
            (focus != 0).then_some(((focus >> 16) as usize, (focus & 0xffff) as usize)),
            (seek != u32::MAX).then_some(seek as usize),
        );
        if seek != u32::MAX {
            *preview = None;
        }
        STEP.store(plan.step(tr.cursor) as u32, Relaxed);
        let mut mix = [[0.; 2]; N];
        if play {
            tr.render(plan, &mut mix);
        } else if preview.is_none() {
            output.fill([0.; 2]);
            return false;
        }
        if let Some(p) = preview.as_mut() {
            let tail = plan.processor.audition(&p.track, &p.notes, p.age, p.gate, &mut mix);
            p.age += N as u32;
            if p.age >= p.gate.saturating_add(tail) {
                *preview = None;
            }
        }
        for i in 0..fade {
            let alpha = (i + 1) as f64 / fade as f64;
            for ch in 0..2 {
                mix[i][ch] = prior[i][ch] + alpha * (mix[i][ch] - prior[i][ch]);
            }
        }
        for (s, m) in output.iter_mut().zip(mix) {
            *s = m.map(|v| v.clamp(-1., 1.) as f32);
        }
        true
    }
}
