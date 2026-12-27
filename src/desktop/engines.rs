//! The UI thread loads, checks and retires native processors. The audio thread
//! only sees a complete plan and acknowledges when the old code is no longer in use.
use super::*;
use crate::engine::processor::{ABI, Processor};
use core::sync::atomic::Ordering::Acquire;

pub(super) type Entry = unsafe extern "C" fn(&[u32; 9]) -> *const Processor;

// Libraries are trusted native code, explicitly selected by the user. Never
// read a code path from a project. The OS releases the last module on exit.
pub(super) struct Module {
    handle: usize,
    close: unsafe fn(usize),
    processor: Processor,
}
impl Module {
    // The loader owns one reference to handle and has looked up the versioned
    // symbol there. Only the matching close function may release that reference.
    pub unsafe fn bind(handle: usize, entry: Option<Entry>, close: unsafe fn(usize)) -> Result<Self> {
        if let Some(entry) = entry {
            let api = unsafe { entry(&ABI) };
            if let Some(&processor) = unsafe { api.as_ref() } {
                return Ok(Self { handle, processor, close });
            }
        }
        unsafe {
            close(handle);
        }
        Err("Incompatible processing engine")
    }
    fn unload(self) {
        unsafe {
            (self.close)(self.handle);
        }
    }
}

#[derive(Default)]
pub(super) struct Engines {
    active: Option<Module>,
    retiring: Option<Module>,
    generation: u32,
}
impl Engines {
    pub fn external(&self) -> bool {
        self.active.is_some()
    }
    pub fn processor(&self) -> Processor {
        self.active.as_ref().map_or(Processor::BUILTIN, |m| m.processor)
    }
    pub fn publish(&self, song: &Song) {
        audio::publish(&Plan::with_processor(song, self.processor()), self.generation);
    }
    pub fn collect(&mut self) {
        if self.retiring.is_some() && audio::ACTIVE_ENGINE.load(Acquire) == self.generation {
            self.retiring.take().unwrap().unload();
        }
    }
    pub fn switch(&mut self, song: &Song, next: Option<Module>) -> Result<()> {
        self.collect();
        if self.retiring.is_some() {
            if let Some(m) = next {
                m.unload();
            }
            return Err("Waiting for audio to finish the previous engine change");
        }
        let processor = next.as_ref().map_or(Processor::BUILTIN, |m| m.processor);
        let plan = Plan::with_processor(song, processor);
        // Exercise both render paths on this thread before making them live.
        let mut check = [[0.; 2]; 384];
        plan.mix(0, &mut check);
        let note = Hit { key: 60, velocity: 96, len: 1, ..Hit::default() };
        let mut notes = [Hit::default(); 4];
        notes[0] = note;
        let mut preview = [[0.; 2]; 384];
        processor.audition(&song.tracks[0], &notes, 0, 6000, &mut preview);
        if check.iter().chain(&preview).flatten().any(|v| !v.is_finite()) {
            if let Some(m) = next {
                m.unload();
            }
            return Err("Engine returned invalid samples");
        }
        self.retiring = core::mem::replace(&mut self.active, next);
        self.generation = self.generation.wrapping_add(1);
        audio::publish(&plan, self.generation);
        Ok(())
    }
}
