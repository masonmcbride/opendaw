//! Room. Recorded responses to single gestures. Compilation embeds the
//! bank so a seek, edit or preview never has to open or decode an audio file.
use super::{
    Articulation, HZ, Timbre,
    alloy::{Axis::*, Point},
    noise, power, slide_phase, smooth,
};

static BANK: &[u8] = include_bytes!("../../assets/room/samples.bin");

// Touch the bank on the host loader thread, before publishing the module.
// Pages can still be reclaimed by the OS under memory pressure.
#[cfg(desktop)]
pub(crate) fn warm() {
    for page in BANK.chunks(4096) {
        core::hint::black_box(page[0]);
    }
    core::hint::black_box(BANK[BANK.len() - 1]);
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
enum Group {
    Soft,
    Medium,
    Hard,
    Nylon,
    Finger,
    Pick,
    Piano,
    Harp,
    Bell,
    Kick,
    Snare,
    Edge,
    Foot,
    Hat,
    Loose,
    Open,
    Crash,
    Floor,
    Low,
    High,
    Cow,
}
use Group::*;

fn word(i: usize) -> usize {
    u16::from_le_bytes([BANK[i], BANK[i + 1]]) as usize
}
fn dword(i: usize) -> u32 {
    u32::from_le_bytes(BANK[i..i + 4].try_into().unwrap())
}
const DIRECTORY: usize = 4;
const ENTRY: usize = 16;

struct Take {
    data: &'static [u8],
    channels: usize,
    root: u8,
    rate: f64,
    scale: f64,
}

impl Group {
    fn take(self, key: u8, up: bool) -> Take {
        let i = DIRECTORY + 4 * self as usize;
        let first = word(i);
        let count = word(i + 2);
        let entries = DIRECTORY + 4 * word(0);
        let at = |j| entries + ENTRY * (first + j);
        // Entries within a group are sorted by pitch or stroke strength.
        let mut lo = 0;
        let mut hi = count - 1;
        while lo < hi {
            let mid = (lo + hi) / 2;
            // At equal distances either take is valid. Vary the choice
            // without varying the requested pitch.
            if key as u16 * 2 + up as u16 <= BANK[at(mid)] as u16 + BANK[at(mid + 1)] as u16 {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        let row = at(lo);
        let channels = BANK[row + 1] as usize;
        let start = entries + ENTRY * word(2) + dword(row + 4) as usize;
        let end = start + 2 * channels * dword(row + 8) as usize;
        Take {
            data: &BANK[start..end],
            root: BANK[row],
            channels,
            rate: word(row + 2) as f64 / HZ,
            scale: f32::from_bits(dword(row + 12)) as f64 / 32768.,
        }
    }
}

impl Take {
    // Cubic interpolation in the source recording. The symmetric term
    // varies the brightness of the contact without moving its onset.
    fn read(&self, pos: f64, channel: usize, dark: f64) -> f64 {
        let i = pos as usize;
        let frac = pos - i as f64;
        let at = |frame| {
            let j = (frame * self.channels + channel) * 2;
            i16::from_le_bytes([self.data[j], self.data[j + 1]]) as f64
        };
        let a = at(i - 1);
        let b = at(i);
        let c = at(i + 1);
        let d = at(i + 2);
        let u = c - a;
        let v = 2. * a - 5. * b + 4. * c - d;
        let w = 3. * (b - c) + d - a;
        b + 0.5 * (frac * (u + frac * (v + w * frac)) + dark * (a + c - 2. * b + frac * w))
    }

    // Average a wider source interval when a high key or upward slide
    // skips input frames. Bound work even for extreme transpositions.
    fn downsample(&self, pos: f64, speed: f64, ch: usize, dark: f64) -> f64 {
        if speed <= 1.05 {
            return self.read(pos, ch, dark);
        }
        let n = (speed * 2. + 1.).min(32.) as usize;
        let step = speed / n as f64;
        let start = pos - (n - 1) as f64 * step * 0.5;
        let stop = (self.data.len() / (2 * self.channels) - 2) as f64;
        let mut y = 0.;
        for j in 0..n {
            let x = start + j as f64 * step;
            if x >= 1. && x < stop {
                y += self.read(x, ch, dark);
            }
        }
        y / n as f64
    }
}

// Nearest recordings are chosen in the common instrument coordinates.
// Compact support keeps a full-weight steel string free of cymbal bleed.
pub(super) fn affinities(p: Point) -> [f32; 6] {
    let mut a =
        [Point::GUITAR, Point::BASS, Point::HARP, Point::BELL, Point::COWBELL, Point::HATS].map(|q| {
            let mut d = 0.;
            for (axis, weight) in [
                (Metal, 2.),
                (Register, 1.7),
                (Pickup, 0.8),
                (Stiffness, 0.35),
                (Double, 0.5),
                (Body, 0.8),
                (Motion, 0.3),
                (Contact, 0.4),
                (Release, 0.25),
                (Loss, 0.09),
                (Damping, 0.12),
                (Noise, 0.63),
                (Scrape, 0.32),
                (Octave, 0.07),
            ] {
                let diff = p.value(axis) - q.value(axis);
                d += weight * diff * diff;
            }
            let k = 1. / (0.035 + d);
            k * k * k
        });
    let max = a.iter().copied().fold(0., f64::max);
    for x in &mut a {
        *x = (*x / max - 0.025).max(0.);
    }
    let sum: f64 = a.iter().sum();
    a.map(|x| (x / sum) as f32)
}

impl Timbre {
    pub(super) fn recorded_tail(&self, dry: f64) -> f64 {
        let p = self.patch.point;
        let cymbal = p.value(Register) * smooth((p.value(Release) - 0.4) / 0.26);
        let shell = smooth((self.mix[6] + self.mix[7] - 0.1) / 0.7);
        dry.max(0.44 * shell).max(0.21 + 1.32 * cymbal)
    }

    pub(super) fn recorded(
        &self,
        out: &mut [[f64; 2]],
        age: u32,
        hold: u32,
        key: u8,
        velocity: u8,
        art: Articulation,
    ) {
        if art.sub == 100 {
            return;
        }
        let p = self.patch.point;
        let family = self.patch.weight as f64;
        let v = velocity as f64 / 127.;
        let seed =
            ((art.step as u32) << 24) | ((key as u32) << 16) | ((velocity as u32) << 8) | art.pulse as u32;
        let human = noise(seed.wrapping_mul(73));
        let layer = if velocity < 63 {
            0
        } else if velocity < 100 {
            1
        } else {
            2
        };
        let tail = self.tail() as f64;
        let slide = (key as i16 + art.slide as i16).clamp(0, 127) - key as i16;
        let bend = power(slide as f64 / 12.);
        let play = |out: &mut [[f64; 2]],
                    group: Group,
                    weight: f64,
                    level: f64,
                    shift: f64,
                    delay: f64,
                    dark: f64| {
            if weight <= 0.00001 {
                return;
            }
            let hit = group as usize >= Kick as usize;
            let take = group.take(if hit { layer } else { key }, human > 0.);
            let semitones = shift + if hit { 0. } else { key as f64 - take.root as f64 };
            let speed = take.rate * power(semitones / 12.);
            let end = speed * bend;
            let stop = (take.data.len() / (2 * take.channels) - 2) as f64;
            let level = weight * level * v * (1. - art.sub as f64 * 0.01) * take.scale;
            let start = delay * HZ;
            let gate = hold as f64;
            let pad = if group == Piano { self.mix[0] } else { 0. };
            let mute = if hit {
                0.
            } else {
                (1. - smooth((gate / HZ - 0.045) / 0.14)) * (1. - smooth((tail - 7800.) / 9500.))
            };
            let reflect = !hit && !matches!(group, Finger | Pick);
            let position = |t| 1. + if art.slide == 0 { speed * t } else { slide_phase(speed, end, t, hold) };
            for (i, dst) in out.iter_mut().enumerate() {
                let sample = (age as usize + i) as f64;
                let t = sample - start;
                if t < 0. {
                    continue;
                }
                let pos = position(t);
                if sample >= gate + tail || (pos >= stop && (!reflect || position(t - 0.0321 * HZ) >= stop)) {
                    break;
                }
                let release = ((sample - gate) / tail).max(0.);
                let env = (1. - release) * (1. - release);
                let onset = 1. - pad * (1. - smooth(t / (0.095 * HZ)));
                let gain = level * env * onset * (1. - mute * smooth(t / (0.14 * HZ)) * 0.72);
                let rate = if art.slide == 0 {
                    speed
                } else {
                    speed + (end - speed) * smooth(2. * t / gate.max(1.) - 1.)
                };
                let mut l = if pos < stop { take.downsample(pos, rate, 0, dark) } else { 0. };
                let mut r = if take.channels == 1 { l } else { take.downsample(pos, rate, 1, dark) };
                // Mono string close mics get quiet, high-damped early
                // reflections. Re-evaluate the delayed slide at its own age.
                if reflect {
                    let wall = |delay: f64| {
                        let at = t - delay * HZ;
                        if at < 0. {
                            return 0.;
                        }
                        let x = position(at);
                        if x < stop { take.read(x, 0, 0.92) } else { 0. }
                    };
                    let depth = 0.06 + 0.08 * p.value(Body);
                    let a = wall(0.0113);
                    let b = wall(0.0187);
                    let c = wall(0.0321);
                    l += depth * (a - 0.48 * b + 0.36 * c);
                    r += depth * (b - 0.53 * c - 0.25 * a);
                }
                dst[0] += gain * l * self.gain[0];
                dst[1] += gain * r * self.gain[1];
            }
        };
        if family > 0. {
            let [guitar, bass, harp, bell, cow, hat] = self.captures.map(|a| a as f64 * family);
            let hard = p.value(Hardness);
            let dark = 0.48 * (1. - hard) + 0.20 * p.value(Damping);
            let strike = v + 0.12 * (hard - 0.72) + 0.065 * human;
            let soft = smooth((0.55 - strike) / 0.12);
            let strong = smooth((strike - 0.72) / 0.12);
            let nylon = smooth((0.84 - hard) / 0.53);
            // Opposite strokes lead with opposite ends of the chord. Each pitch retains its offset
            // across seeks and the next attack never depends on callback order.
            let rake = smooth((key as f64 - 36.) / 32.);
            let upstroke = (art.step / 2 + art.pulse) % 2 == 1;
            let travel = if upstroke { 1. - rake } else { rake };
            let stagger = 0.002 + 0.011 * travel + 0.0018 * human;
            let drift = 0.042 * human * p.value(Motion);
            let steel = guitar * (1. - nylon);
            let force = 3.31 + 1.28 * smooth((p.value(Drive) - 0.45) / 0.29);
            for (group, amount) in [(Soft, soft), (Medium, 1. - soft - strong), (Hard, strong)] {
                // Compensate for energy loss between unrelated recordings.
                play(out, group, steel * amount * (1. + 0.78 * (1. - amount)), force, drift, stagger, dark);
            }
            play(out, Nylon, guitar * nylon, 3.31, drift, stagger, dark);
            let pick = smooth((hard - 0.4) / 0.4);
            play(out, Finger, bass * (1. - pick), 3.98, 0., 0., dark);
            play(out, Pick, bass * pick, 3.98, 0., 0., dark);
            play(out, Harp, harp, 3.05, 0., stagger, dark);
            play(out, Bell, bell, 2.1, 0., 0., dark);
            play(out, Cow, cow, 2.6, (key as f64 - 72.) * 0.15, 0., dark);
            let openness = p.value(Release);
            let crash = smooth((openness - 0.55) / 0.10);
            let open = smooth((openness - 0.39) / 0.14);
            let loose = smooth((openness - 0.31) / 0.11);
            let foot = smooth((0.30 - openness) / 0.18);
            let shake = human * 0.45;
            play(out, Foot, hat * foot, 2.2, shake, 0., dark);
            play(out, Hat, hat * (1. - foot) * (1. - loose), 3.45, shake, 0., dark);
            play(out, Loose, hat * loose * (1. - open), 2.35, shake, 0., dark);
            play(out, Open, hat * open * (1. - crash), 2.35, shake, 0., dark);
            play(out, Crash, hat * crash, 3.1, shake, 0., dark);
        }
        if family < 1. {
            let keyboard = self.mix[0] + self.mix[4];
            let kick = self.mix[6];
            let snare = self.mix[7];
            let sum = keyboard + kick + snare;
            if sum <= 0. {
                return;
            }
            let amount = (1. - family) / sum;
            let tom = smooth((4. * kick * snare / (sum * sum) - 0.23) / 0.61);
            let dark = (0.7 - 0.48 * self.color).clamp(0., 0.68);
            play(out, Piano, keyboard * amount, 2.42, 0., 0., dark);
            play(out, Kick, kick * amount * (1. - tom), 2.96, 0.15 * human, 0., dark);
            let edge = 1. - smooth((v - 0.29 + 0.045 * human) / 0.38);
            play(out, Snare, snare * amount * (1. - tom) * (1. - edge), 3.34, 0.28 * human, 0., dark);
            play(out, Edge, snare * amount * (1. - tom) * edge, 3.12, 0.28 * human, 0., dark);
            let (drum, root) = if key < 44 {
                (Floor, 40.)
            } else if key < 51 {
                (Low, 47.)
            } else {
                (High, 54.)
            };
            play(out, drum, (kick + snare) * amount * tom, 2.6, (key as f64 - root) * 0.62, 0., dark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Hit, Plan, Song, manifold::Sound, processor::Processor};

    #[test]
    fn index_covers_the_bank_and_selects_real_layers() {
        let entries = DIRECTORY + word(0) * 4;
        let mut index = 0;
        let mut bytes = 0;
        assert_eq!(word(0), Cow as usize + 1);
        for group in 0..word(0) {
            let row = DIRECTORY + 4 * group;
            assert_eq!(word(row), index);
            let count = word(row + 2);
            assert!(count > 0);
            for j in 0..count {
                let offset = entries + index * ENTRY;
                if j > 0 {
                    assert!(BANK[offset] > BANK[offset - ENTRY]);
                }
                let channels = BANK[offset + 1] as usize;
                assert!((1..=2).contains(&channels));
                assert!(matches!(word(offset + 2), 32000 | 48000));
                assert_eq!(dword(offset + 4) as usize, bytes);
                assert!(dword(offset + 8) > 4);
                bytes += dword(offset + 8) as usize * channels * 2;
                let gain = f32::from_bits(dword(offset + 12));
                assert!(gain.is_finite() && gain > 0.);
                index += 1;
            }
        }
        assert_eq!(index, word(2));
        assert_eq!(entries + index * ENTRY + bytes, BANK.len());
        assert_eq!(Medium.take(61, false).root, 60);
        assert_eq!(Medium.take(61, true).root, 62);
        assert!(Soft.take(60, false).data != Hard.take(60, false).data);
        assert!(Hat.take(1, false).data != Hat.take(2, false).data);
    }

    #[test]
    fn strokes_vary_and_seek_into_the_same_chord_as_preview() {
        let mut song = Song::initial(false);
        song.bpm = 120;
        song.tracks[0].sound = Sound { x: 692, y: 500, level: 45, tone: 62, decay: 75, ..Sound::default() };
        let mut notes = [Hit::default(); 4];
        for (i, key) in [45, 52, 61].into_iter().enumerate() {
            notes[i] = Hit { key, velocity: 92, step: 2, len: 4, slide: 5, repeats: 1 };
            song.patterns[0][i] = notes[i];
        }
        let plan = Plan::compile(&song);
        let mut full = vec![[0.; 2]; plan.release as usize + 64];
        plan.mix(0, &mut full);
        let mut preview = vec![[0.; 2]; full.len() - 12000];
        for (i, chunk) in preview.chunks_mut(113).enumerate() {
            Processor::BUILTIN.audition(&song.tracks[0], &notes, i as u32 * 113, 24000, chunk);
        }
        assert!(full[12000..] == preview);
        for start in [12048, 12867, 14999, 23445, 32176, 37515, plan.release as usize - 100] {
            let mut part = [[0.; 2]; 137];
            plan.mix(start as u32, &mut part);
            assert!(full[start..start + part.len()] == part);
        }
        let stroke = |step| {
            let mut a = [[0.; 2]; 2048];
            let h = Hit { step, repeats: 0, ..notes[0] };
            Processor::BUILTIN.audition(
                &song.tracks[0],
                &[h, Hit::default(), Hit::default(), Hit::default()],
                0,
                24000,
                &mut a,
            );
            a
        };
        assert!(stroke(0) != stroke(2));
        assert!(stroke(2) == stroke(2));
    }

    #[test]
    fn extremes_and_natural_sample_end_are_bounded() {
        for point in [Point::GUITAR, Point::BASS, Point::HATS, Point::COWBELL, Point::HARP, Point::BELL] {
            let t = Timbre::resolve(Sound { level: 65, ..Sound::default() }, Some(point));
            for (key, slide) in [(0, -24), (33, 24), (64, -24), (107, 20), (127, 24)] {
                for age in [0, 512, 5800, 42123, 108000, 200000] {
                    let mut block = [[0.; 2]; 512];
                    t.play(
                        &mut block,
                        age,
                        160000,
                        key,
                        124,
                        Articulation { slide, ..Articulation::default() },
                    );
                    assert!(block.iter().flatten().all(|v| v.is_finite()));
                }
            }
        }
        let t = Timbre::resolve(Sound { level: 50, ..Sound::default() }, Some(Point::GUITAR));
        let mut a = [[0.; 2]; 512];
        t.mix(&mut a, 118000, 180000, 60, 105);
        assert!(a.iter().flatten().all(|v| *v == 0.));
    }
}
