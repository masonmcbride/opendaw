//! A continuous instrument space for picked, struck and rattling sounds.
//! A Point describes the instrument. Key, velocity and gate describe the gesture.
#[cfg(alloy)]
use super::strings::Amp;
use super::{Sound, power, smooth};

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(usize)]
pub enum Axis {
    Contact,
    Pickup,
    Hardness,
    Stiffness,
    Metal,
    Register,
    Loss,
    Damping,
    Release,
    Noise,
    Scrape,
    Drive,
    Motion,
    Double,
    Octave,
    Body,
}
use Axis::*;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Point([f32; 16]);

impl Point {
    // Coordinates in enum order, scaled to percentages for the chart below.
    const fn percent(x: [u8; 16]) -> Self {
        let mut p = [0.; 16];
        let mut i = 0;
        while i < x.len() {
            assert!(x[i] <= 100);
            p[i] = x[i] as f32 / 100.;
            i += 1;
        }
        Self(p)
    }
    #[rustfmt::skip]
    pub const GUITAR: Self = Self::percent([23, 42, 77, 17,  0,   0, 34, 27, 61,  0, 66, 31, 58, 70, 14, 70]);
    #[rustfmt::skip]
    pub const RHYTHM: Self = Self::percent([12, 33, 94, 15,  0,   0, 26, 25, 50,  0, 88, 82, 21, 44,  1, 95]);
    #[rustfmt::skip]
    pub const BASS: Self   = Self::percent([38, 76, 56, 16,  0,   0,  6, 58, 40,  0, 26,  0,  0,  0,  0, 19]);
    #[rustfmt::skip]
    pub const HARP: Self   = Self::percent([49, 67, 39,  6,  0,   0, 15, 50, 96,  0,  6,  0,  4, 12, 12, 21]);
    #[rustfmt::skip]
    pub const BELL: Self   = Self::percent([33, 41, 66, 66, 69,   0, 29, 36, 81,  0, 12,  0,  2, 12, 21, 30]);
    #[rustfmt::skip]
    pub const COWBELL: Self= Self::percent([14, 38, 96, 45,100,   4, 62, 58, 45,  3, 63,  0,  0,  0,  0, 44]);
    #[rustfmt::skip]
    pub const HATS: Self   = Self::percent([12, 22, 78, 91, 96, 100, 95, 70, 39, 85, 35,  0,  0,  5,  0,  8]);

    pub fn value(self, axis: Axis) -> f64 {
        self.0[axis as usize] as f64
    }
    pub fn with(mut self, axis: Axis, value: f64) -> Option<Self> {
        if !(0.0..=1.0).contains(&value) {
            return None;
        }
        self.0[axis as usize] = value as f32;
        Some(self)
    }
    pub fn toward(self, other: Self, t: f64) -> Option<Self> {
        if !(0.0..=1.0).contains(&t) {
            return None;
        }
        Some(Self(core::array::from_fn(|i| ((1. - t) * self.0[i] as f64 + t * other.0[i] as f64) as f32)))
    }

    // Two local directions stay live even at the center of a region.
    fn local(mut self, s: Sound, x: u16, y: u16) -> Self {
        for (axis, delta) in [(Pickup, s.x as f64 - x as f64), (Body, s.y as f64 - y as f64)] {
            self = self.with(axis, (self.value(axis) + delta * 0.001).clamp(0., 1.)).unwrap();
        }
        self
    }

    fn controls(mut self, tone: f64, decay: f64) -> Self {
        let electric = smooth(self.value(Drive) * 4.);
        for (axis, delta) in [
            (Contact, -0.19 * tone),
            (Hardness, 0.39 * tone),
            (Drive, electric * 0.48 * tone),
            (Loss, -0.44 * decay),
            (Damping, -0.39 * decay),
            (Release, 0.65 * decay),
        ] {
            self = self.with(axis, (self.value(axis) + delta).clamp(0., 1.)).unwrap();
        }
        self
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Patch {
    pub point: Point,
    pub weight: f32,
}
impl Patch {
    pub fn map(s: Sound, w: &[f64; 9]) -> Self {
        // Compact shoulders give pure anchors. The chart retains the old
        // drum and keyboard regions outside this family of resonators.
        let anchors =
            [(1, Point::RHYTHM), (2, Point::BELL), (3, Point::BASS), (5, Point::GUITAR), (8, Point::HATS)];
        let mut point = Point::HARP;
        let mut total = 0.;
        for (i, target) in anchors {
            let mass = w[i] * smooth((w[i] - 0.065) / 0.12);
            if mass > 0. {
                total += mass;
                let (x, y) = super::CENTERS[i];
                point = point.toward(target.local(s, x, y), mass / total).unwrap();
            }
        }
        point = Point::HARP.toward(point, smooth(total / 0.1)).unwrap();
        let mut weight = smooth((total - 0.1) / 0.69);
        let glass = smooth((4. * w[5] * w[2] - 0.10) / 0.8);
        point = point.with(Octave, point.value(Octave) * (1. - glass) + 0.86 * glass).unwrap();
        for (x, y, anchor) in [(275, 353, Point::HARP), (946, 486, Point::COWBELL)] {
            let dx = (s.x as f64 - x as f64) / 160.;
            let dy = (s.y as f64 - y as f64) / 160.;
            let amount = smooth(1. - dx * dx - dy * dy);
            point = point.toward(anchor.local(s, x, y), amount).unwrap();
            weight += (1. - weight) * amount;
        }
        let point = point.controls(s.tone as f64 / 100. - 0.5, s.decay as f64 / 100. - 0.5);
        Self { point, weight: weight as f32 }
    }
    pub fn attack(self, dry: f64) -> f64 {
        let contact = 0.0007 + 0.004 * (1. - self.point.value(Hardness));
        dry * (1. - self.weight as f64) + contact * self.weight as f64
    }
    pub fn tail(self, dry: f64) -> f64 {
        let release = 0.05 * power(4. * self.point.value(Release));
        dry * (1. - self.weight as f64) + release * self.weight as f64
    }
    #[cfg(alloy)]
    pub fn amp(self, gain: [f64; 2]) -> Option<Amp> {
        let d = self.point.value(Drive);
        let wet = smooth(d * 1.94) * self.weight as f64;
        (wet > 0.).then_some(Amp { wet, drive: 0.9 + 8.7 * d * d, gain })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Hit, Plan, Song, TRACKS, manifold::Timbre, score};

    #[test]
    fn patch_domain_and_paths() {
        let (a, b) = (Point::GUITAR, Point::COWBELL);
        for n in [f64::NAN, f64::INFINITY, 1.001, -0.01] {
            assert!(a.with(Motion, n).is_none() && a.toward(b, n).is_none());
        }
        assert_eq!(a.toward(b, 0.), Some(a));
        assert_eq!(a.toward(b, 1.), Some(b));
        assert_eq!(a.toward(b, 0.75), b.toward(a, 0.25));
        let mid = a.toward(b, 0.5).unwrap();
        assert_eq!(mid.value(Metal), 0.5);
        assert_eq!(mid.with(Double, 0.).unwrap().value(Metal), 0.5);
    }

    #[test]
    fn chart_reaches_instruments_and_both_local_directions() {
        for (x, y, target) in [
            (692, 500, Point::GUITAR),
            (466, 168, Point::RHYTHM),
            (118, 545, Point::BASS),
            (855, 790, Point::HATS),
            (275, 353, Point::HARP),
            (946, 486, Point::COWBELL),
        ] {
            let at = |x, y| Timbre::new(Sound { x, y, tone: 50, decay: 50, ..Sound::default() }).patch;
            assert_eq!(at(x, y).weight, 1.);
            assert_eq!(at(x, y).point, target);
            assert_ne!(at(x + 1, y).point.value(Pickup), target.value(Pickup));
            assert_ne!(at(x, y + 1).point.value(Body), target.value(Body));
        }
    }

    #[test]
    fn independent_points_survive_seek_slide_and_release() {
        let mut s = Song::initial(false);
        s.bpm = 120;
        s.tracks[0].layer.level = 15;
        s.tracks[0].interval = 7;
        s.patterns[0][0] = Hit { len: 2, velocity: 119, slide: 12, key: 53, ..Hit::default() };
        let mut points = [[None; 2]; TRACKS];
        let mut previous = vec![[0.; 2]; 56000];
        for i in 0..=10 {
            points[0] = [Point::GUITAR.toward(Point::HATS, i as f64 / 10.), Some(Point::HARP)];
            let plan = Plan::with_points(&s, &points);
            let mut full = vec![[0.; 2]; previous.len()];
            plan.mix(0, &mut full);
            assert!(full.iter().flatten().all(|x| x.is_finite() && x.abs() < 1.));
            assert_ne!(&previous[1200..1300], &full[1200..1300]);
            for at in [12, 730, 1962, 6854, 11990, 12312, plan.release as usize - 170] {
                let mut part = [[0.; 2]; 137];
                plan.mix(at as u32, &mut part);
                assert_eq!(&full[at..at + part.len()], &part);
            }
            assert!(full[plan.release as usize..].iter().flatten().all(|x| *x == 0.));
            previous = full;
        }
    }

    #[test]
    fn flat_score_and_chart_match_direct_guitar_chord() {
        let mut s = Song::initial(false);
        s.bpm = 120;
        s.tracks[0].sound = Sound { x: 692, y: 500, tone: 50, decay: 50, level: 47, ..Sound::default() };
        for (i, key) in [45, 52, 60].into_iter().enumerate() {
            s.patterns[0][i] = Hit { key, velocity: 105, len: 16, ..Hit::default() };
        }
        let mut direct = Vec::new();
        let mut points = [[None; 2]; TRACKS];
        points[0][0] = Some(Point::GUITAR);
        // Make the direct point prove it does not depend on the current chart.
        let mut other = s;
        other.tracks[0].sound.x = 12;
        other.tracks[0].sound.tone = 0;
        Plan::with_points(&other, &points)
            .export(|bytes| {
                direct.extend_from_slice(bytes);
                Ok(())
            })
            .unwrap();
        let mut mapped = Vec::new();
        Plan::compile(&s)
            .export(|bytes| {
                mapped.extend_from_slice(bytes);
                Ok(())
            })
            .unwrap();
        assert!(direct == mapped);
        let notes = b"OD1 960\ntempo 0 500000\nsound 0 692 500 47 0 50 50\n0 3840 0 0 45 105\n0 3840 0 0 52 105\n0 3840 0 0 60 105\n";
        let mut flat = Vec::new();
        score::render(&score::Score::load(notes).unwrap(), |bytes| {
            flat.extend_from_slice(bytes);
            Ok(())
        })
        .unwrap();
        assert!(direct == flat);
    }
}
