//! Optional string processor. All time-dependent terms are functions of note
//! age. The amp's finite history comes from the score, including after seeks.
use super::TAU;
#[cfg(test)]
use super::sine;

#[cfg_attr(windows, link(name = "ucrtbase", kind = "raw-dylib"))]
unsafe extern "C" {
    fn sqrt(x: f64) -> f64;
}

pub(super) fn ratio(n: f64, b: f64) -> f64 {
    n * unsafe { sqrt((1. + b * n * n) / (1. + b)) }
}
pub(super) fn resonance(freq: f64, center: f64, width: f64) -> f64 {
    let x = (freq - center) / width;
    1. / (1. + x * x)
}

// Fold to [-pi/2,pi/2] before the odd Taylor polynomial. The truncation
// error there is below 7e-10. No block-relative oscillator state or tables.
pub(super) fn wave(cycles: f64) -> f64 {
    let r = cycles - ((cycles + 0.5) as u32) as f64;
    let x = TAU * (0.25 - (r.abs() - 0.25).abs()).copysign(r);
    let t = x * x;
    let a = 1. / 362880. + t * (-1. / 39916800. + t / 6227020800.);
    x * (1. + t * (-1. / 6. + t * (1. / 120. + t * (-1. / 5040. + t * a))))
}

// Sum the notes of one track before the nonlinear stage. Its 2x signal is
// band-limited by a short speaker response before returning to 48 kHz.
#[cfg(strings)]
pub(in crate::engine) const HISTORY: usize = 19;
#[cfg(alloy)]
pub(in crate::engine) const HISTORY: usize = 19 + 58;
const BLOCK: usize = 384;
#[derive(Copy, Clone)]
pub(in crate::engine) struct Amp {
    pub(super) wet: f64,
    pub(super) drive: f64,
    pub(super) gain: [f64; 2],
}
// First half and center of a symmetric 33-tap Blackman-windowed FIR at
// 96 kHz. 1.45 LP(5350 Hz) - 0.45 LP(1900 Hz), both normalized to unity.
const CAB: [f64; 17] = [
    0.,
    -0.000161740424,
    -0.000792026941,
    -0.002050707758,
    -0.003922085319,
    -0.006053947479,
    -0.007615488527,
    -0.007276323232,
    -0.003394112840,
    0.005571182236,
    0.020500327122,
    0.041089986892,
    0.065569243338,
    0.090818106994,
    0.112925240981,
    0.128065917391,
    0.133452855134,
];
fn saturate(x: f64) -> f64 {
    x / unsafe { sqrt(1. + x * x) }
}

impl Amp {
    pub fn render(&self, out: &mut [[f64; 2]], mut fill: impl FnMut(usize, &mut [[f64; 2]])) {
        for (i, chunk) in out.chunks_mut(BLOCK).enumerate() {
            let n = chunk.len();
            let mut input = [[0.; 2]; BLOCK + HISTORY];
            fill(i * BLOCK, &mut input[..n + HISTORY]);
            for ch in 0..2 {
                let gain = self.gain[ch];
                if gain == 0. {
                    continue;
                }
                let scale = self.drive / gain;
                #[cfg(strings)]
                let output = 1.38 * gain;
                #[cfg(alloy)]
                let output = gain * (0.92 + 0.36 * super::smooth((self.drive - 4.) / 3.5));
                let mut up = [0.; 2 * (BLOCK + HISTORY)];
                for k in 1..n + HISTORY - 2 {
                    let midpoint =
                        (9. * (input[k][ch] + input[k + 1][ch]) - input[k - 1][ch] - input[k + 2][ch]) / 16.;
                    up[2 * k] = saturate(input[k][ch] * scale);
                    up[2 * k + 1] = saturate(midpoint * scale);
                }
                #[cfg(alloy)]
                for k in (116..up.len()).rev() {
                    // A short, causal speaker response. Keep the upper mids
                    // present and soften the low end entering the cabinet.
                    up[k] = 0.90 * up[k] - 0.26 * up[k - 11] + 0.21 * up[k - 31] - 0.18 * up[k - 53]
                        + 0.14 * up[k - 79]
                        - 0.12 * up[k - 116];
                }
                for (j, dst) in chunk.iter_mut().enumerate() {
                    let mid = 2 * (j + HISTORY - 2) - 16;
                    let mut y = up[mid] * CAB[16];
                    for k in 1..=16 {
                        y += CAB[16 - k] * (up[mid - k] + up[mid + k]);
                    }
                    let clean = input[j + HISTORY][ch];
                    dst[ch] += clean + self.wet * (output * y - clean);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oscillator_and_cabinet_response() {
        for i in 0..=10000 {
            let phase = i as f64 / 10000.;
            assert!((wave(phase) - sine(phase)).abs() < 7e-10);
        }
        let response = |hz: f64| {
            CAB[16] + (1..=16).map(|n| 2. * CAB[16 - n] * sine(hz * n as f64 / 96000. + 0.25)).sum::<f64>()
        };
        assert!((response(0.) - 1.).abs() < 1e-10);
        assert!(response(1500.) > 0.95);
        assert!(response(12000.).abs() < 0.01);
    }
}
