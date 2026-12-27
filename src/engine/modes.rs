//! Alloy's analytic modal realization of an instrument point.
use super::{
    HZ,
    alloy::{Axis::*, Patch},
    noise, power, sine, slide_phase, smooth,
    strings::{ratio, resonance, wave},
};

// The low split pair carries the clank, the irregular higher modes spread
// the attack. These are design ratios, not measurements of a specific bell.
const PLATE: [f64; 24] = [
    1., 1.489, 2.38, 3.67, 4.07, 5.46, 6.92, 8.11, 8.72, 10.33, 11.79, 12.2, 13.71, 15.32, 16.94, 17.67,
    18.41, 19.66, 20.27, 22.45, 23.73, 24.2, 26.32, 27.81,
];
#[derive(Clone, Copy, Default)]
struct Mode {
    ratio: f64,
    gain: f64,
    bite: f64,
    octave: f64,
}
pub(super) struct Strike {
    modes: [Mode; PLATE.len()],
    count: usize,
    pitch: f64,
    end: f64,
    gate: u32,
    offset: f64,
    seed: u32,
    loss: f64,
    damping: f64,
    motion: f64,
    double: f64,
    octave: f64,
    hiss: f64,
    scrape: f64,
    tension: f64,
}

impl Patch {
    pub fn strike(self, key: u8, destination: u8, velocity: f64, gate: u32, pulse: u8) -> Option<Strike> {
        if self.weight == 0. {
            return None;
        }
        let p = self.point;
        let register = p.value(Register);
        // Interpolate in octaves. At the top of the range the plate
        // retains 8% of the note's pitch travel around a 3.5 octave lift.
        let tune = |k: u8| {
            let octaves = (k as f64 - 69.) / 12.;
            440. * power(octaves * (1. - 0.92 * register) + 3.5 * register) / HZ
        };
        let start = 440. * power((key as f64 - 69.) / 12.);
        let seed = (pulse as u32).wrapping_mul(0x94d049bb) ^ (start * 1234.) as u32;
        let tuning = 1. + 0.003 * p.value(Motion) * noise(seed ^ 73);
        let pitch = tune(key) * tuning;
        let end = tune(destination) * tuning;
        let peak = pitch.max(end);
        let stiffness = 0.00001 * power(12. * p.value(Stiffness));
        let metal = p.value(Metal);
        let hardness = p.value(Hardness) * (0.53 + 0.47 * velocity);
        let mute =
            (1. - smooth((gate as f64 / HZ - 0.05) / 0.21)) * (1. - smooth((p.value(Release) - 0.28) / 0.27));
        let pick = 0.055 + 0.40 * p.value(Contact);
        let pickup = 0.065 + 0.41 * p.value(Pickup);
        let mut modes = [Mode::default(); PLATE.len()];
        let mut count = 0;
        for (i, mode) in modes.iter_mut().enumerate() {
            let n = (i + 1) as f64;
            let r = (1. - metal) * ratio(n, stiffness) + metal * PLATE[i];
            let taper = smooth((0.465 - r * peak) / 0.065);
            if taper == 0. {
                break;
            }
            let hz = r * pitch * HZ;
            let string = sine(n * 0.5 * pick) * sine(n * 0.5 * pickup) / (n * sine(0.5 * pick));
            let plate = (0.86 + 0.14 * sine(n * pick)) * (0.68 + 0.32 * sine(n * pickup))
                / (1. + 0.24 * (n - 1.) * (n - 1.));
            let touch = 1. / (1. + (n * n - 1.) * (0.0006 + 0.025 * (1. - hardness)));
            let response = 1.
                + p.value(Body)
                    * (0.48 * resonance(hz, 256., 143.)
                        + 0.86 * resonance(hz, 1620., 630.)
                        + 1.11 * resonance(hz, 3020., 870.)
                        - 0.62 * resonance(hz, 0., 168.));
            // A small contact area excites an extra bridge transient. Its
            // upper modes disappear early, even on a long, ringing chord.
            let gain = ((1. - metal) * string + metal * plate) * response * touch * taper;
            let bite = gain * (0.14 + 1.55 * resonance(hz, 2760., 1400.)) * hardness;
            *mode = Mode { ratio: r, gain, bite, octave: smooth((0.465 - 2. * r * peak) / 0.065) };
            count += 1;
        }
        Some(Strike {
            modes,
            count,
            pitch,
            end,
            gate,
            seed,
            offset: HZ * p.value(Double) * (0.007 + 0.006 * noise(seed)) * (1. - metal),
            loss: 0.38 * power(7. * p.value(Loss)) + 4.5 * mute,
            damping: 0.006 * power(6.5 * p.value(Damping)) + 0.06 * mute,
            motion: p.value(Motion),
            double: p.value(Double),
            octave: p.value(Octave),
            hiss: p.value(Noise),
            scrape: 0.126 * p.value(Scrape) * velocity * velocity,
            tension: pitch * HZ * 0.024 * (0.003 + 0.014 * hardness * hardness) * (1. - metal),
        })
    }
}

impl Strike {
    fn phase(&self, age: f64) -> f64 {
        if self.pitch == self.end {
            self.pitch * age
        } else {
            slide_phase(self.pitch, self.end, age, self.gate)
        }
    }

    // Evaluate the delayed course at its own *musical* age, even inside a
    // slide. No delay line or oscillators are carried between audio blocks.
    pub fn sample(&self, sample: u32) -> (f64, f64) {
        let age = sample as f64 - self.offset;
        if age <= 0. {
            return (0., 0.);
        }
        let t = age / HZ;
        let drift = self.pitch * HZ * self.motion * 0.00155;
        let phase =
            self.phase(age) + self.tension * (1. - power(-60. * t)) + drift * (sine(0.83 * t + 0.25) - 1.);
        let delayed = (age - 739.).max(0.);
        let dt = delayed / HZ;
        let pair = self.phase(delayed) * 1.0041 + drift * sine(dt * 0.64);
        let q = power(-self.damping * t);
        let q2 = q * q;
        let (mut loss, mut step) = (q, q * q2);
        let bite = power(-34. * t);
        let (mut main, mut second, mut upper, mut room) = (0., 0., 0., 0.);
        let room_age = (age - 1963.).max(0.);
        let reflection = self.phase(room_age) * 0.9973;
        for (i, m) in self.modes[..self.count].iter().enumerate() {
            let a = (m.gain + bite * m.bite) * loss;
            let phi = m.ratio * phase;
            main += a * wave(phi);
            if i < 9 && self.double > 0. {
                second += a * wave(pair * m.ratio);
                room += a * wave(reflection * m.ratio);
            }
            if i < 9 && self.octave > 0. {
                upper += a * m.octave * wave(1.998 * phi);
            }
            loss *= step;
            if loss < 1e-12 {
                break;
            }
            step *= q2;
        }
        let bloom = self.octave * (1. - power(-14. * t));
        let dry = main * (1. - 0.52 * bloom) + upper * bloom;
        let blend = self.double * 0.42 * smooth(dt / 0.008);
        let side = blend * (second - dry);
        let air = self.double * smooth(room_age / 440.) * 0.27 * room;
        let pos = sample.wrapping_add(self.seed);
        let n = noise(pos);
        let high = (n - noise(pos.wrapping_sub(1))) * 0.76;
        let scrape = self.scrape * (1. - t / 0.028).max(0.);
        let attack = (n - noise(pos.wrapping_sub(5))) * scrape;
        let gain = smooth(t * 1700.) * power(-self.loss * t);
        let mid = (dry + side + air) * (1. - self.hiss) + self.hiss * high + attack;
        (gain * mid, gain * (side * 0.64 - air * 0.6) * (1. - self.hiss))
    }
}
