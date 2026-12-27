//! Versioned, in-process DSP interface. Only C-layout values cross the boundary.
//! The host owns timing, immutable input and all storage. No pointers into a
//! session may be retained after a call, and a compiled bank must be movable.
use super::{
    Hit, Song, TRACKS, Track,
    plan::{Instrument, Source},
};
use core::mem::MaybeUninit;

type Voices = [Option<Instrument>; TRACKS];
#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub struct Bank([MaybeUninit<u8>; 8192]);
const _: () = assert!(size_of::<Voices>() <= size_of::<Bank>() && align_of::<Voices>() <= align_of::<Bank>());

// Increment when musical conventions or any interface field changes. Include
// sizes in the handshake so a capacity change is also detected automatically.
#[cfg(any(desktop, test))]
pub const ABI: [u32; 9] = [
    1,
    super::manifold::RATE,
    TRACKS as u32,
    size_of::<Source>() as u32,
    size_of::<Track>() as u32,
    size_of::<Hit>() as u32,
    size_of::<Bank>() as u32,
    align_of::<Bank>() as u32,
    size_of::<Processor>() as u32,
];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Processor {
    prepare: unsafe extern "C" fn(&Song, &mut Bank, &mut [u32; TRACKS]),
    render: unsafe extern "C" fn(&Source, &Bank, usize, usize, u32, u32, *mut [f64; 2], usize),
    preview: unsafe extern "C" fn(&Track, &[Hit; 4], u32, u32, *mut [f64; 2], usize) -> u32,
}
impl Processor {
    pub const BUILTIN: Self = Self { prepare, render, preview };
    pub(super) fn compile(self, song: &Song) -> (Bank, [u32; TRACKS]) {
        let mut bank = Bank([MaybeUninit::uninit(); 8192]);
        let mut tails = [0; TRACKS];
        unsafe {
            (self.prepare)(song, &mut bank, &mut tails);
        }
        (bank, tails)
    }
    pub(super) fn mix(
        self,
        source: &Source,
        bank: &Bank,
        range: (usize, usize),
        offset: u32,
        wrapped: u32,
        out: &mut [[f64; 2]],
    ) {
        unsafe { (self.render)(source, bank, range.0, range.1, offset, wrapped, out.as_mut_ptr(), out.len()) }
    }
    #[cfg(any(desktop, test))]
    pub fn audition(self, track: &Track, notes: &[Hit; 4], age: u32, gate: u32, out: &mut [[f64; 2]]) -> u32 {
        unsafe { (self.preview)(track, notes, age, gate, out.as_mut_ptr(), out.len()) }
    }
}

extern "C" fn prepare(song: &Song, bank: &mut Bank, tails: &mut [u32; TRACKS]) {
    (*bank, *tails) = instruments(song, |_, t| Instrument::new(t));
}

pub(super) fn instruments(song: &Song, build: impl Fn(usize, Track) -> Instrument) -> (Bank, [u32; TRACKS]) {
    let mut bank = Bank([MaybeUninit::uninit(); 8192]);
    let mut tails = [0; TRACKS];
    let solo = song.tracks[..song.count as usize].iter().any(|t| !t.vacant && t.solo);
    let voices: Voices = core::array::from_fn(|i| {
        let t = song.tracks[i];
        let v = (song.active(i) && !t.mute && (!solo || t.solo)).then(|| build(i, t));
        tails[i] = v.as_ref().map_or(0, Instrument::tail);
        v
    });
    unsafe {
        bank.0.as_mut_ptr().cast::<Voices>().write(voices);
    }
    (bank, tails)
}
unsafe extern "C" fn render(
    source: &Source,
    bank: &Bank,
    from: usize,
    to: usize,
    offset: u32,
    wrapped: u32,
    dst: *mut [f64; 2],
    len: usize,
) {
    // The same processor that initialized this bank always consumes it.
    let voices = unsafe { &*bank.0.as_ptr().cast::<Voices>() };
    let output = unsafe { core::slice::from_raw_parts_mut(dst, len) };
    source.mix_bars(voices, from, to, offset, wrapped, output);
}
unsafe extern "C" fn preview(
    track: &Track,
    notes: &[Hit; 4],
    age: u32,
    gate: u32,
    dst: *mut [f64; 2],
    len: usize,
) -> u32 {
    let voice = Instrument::new(*track);
    let output = unsafe { core::slice::from_raw_parts_mut(dst, len) };
    voice.preview(notes, age, gate, output);
    voice.tail()
}

// A compatible silent processor makes it possible to check the precise sample
// where live audio changes engine, independently of OS library loading.
#[cfg(test)]
impl Processor {
    pub fn silent() -> Self {
        extern "C" fn silence(s: &Song, bank: &mut Bank, tails: &mut [u32; TRACKS]) {
            let mut quiet = *s;
            for t in &mut quiet.tracks {
                t.sound.level = 0;
                t.layer.level = 0;
            }
            prepare(&quiet, bank, tails);
        }
        extern "C" fn mute(_: &Track, _: &[Hit; 4], _: u32, _: u32, _: *mut [f64; 2], _: usize) -> u32 {
            0
        }
        Self { prepare: silence, render, preview: mute }
    }
    pub fn invalid() -> Self {
        unsafe extern "C" fn broken(
            _: &Track,
            _: &[Hit; 4],
            _: u32,
            _: u32,
            buf: *mut [f64; 2],
            n: usize,
        ) -> u32 {
            if n > 0 {
                unsafe {
                    (*buf)[0] = f64::NAN;
                }
            }
            0
        }
        Self { preview: broken, ..Self::BUILTIN }
    }
}
