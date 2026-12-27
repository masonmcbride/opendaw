//! Probe local acoustic changes with the real plan renderer, including its amp.
//! rustc +1.90.0 --edition 2024 --cfg desktop --cfg alloy -O examples/alloy-probe.rs -o /tmp/probe
#[allow(dead_code, unused_imports)]
#[path = "../src/engine/mod.rs"]
mod engine;
use engine::{
    Hit, Plan, Song, TRACKS,
    manifold::alloy::{Axis::*, Point},
};

fn response(point: Point) -> Vec<f64> {
    let mut song = Song::initial(false);
    song.bpm = 120;
    let mut patches = [[None; 2]; TRACKS];
    patches[0][0] = Some(point);
    let mut features = Vec::new();
    for (keys, velocity) in [(&[45][..], 62), (&[64][..], 117), (&[40, 47, 54][..], 105)] {
        for (i, &key) in keys.iter().enumerate() {
            song.patterns[0][i] = Hit { key, velocity, len: 2, ..Hit::default() };
        }
        let plan = Plan::with_points(&song, &patches);
        let mut x = vec![[0.; 2]; 32768];
        plan.mix(0, &mut x);
        // Separate channel autocorrelations retain onset, spectral envelope
        // and release. A per-gesture normalization removes overall gain.
        let norm = x.iter().flatten().map(|v| v * v).sum::<f64>();
        assert!(norm.is_finite() && norm > 0.);
        for block in x.chunks_exact(1024) {
            for ch in 0..2 {
                for lag in [0, 1, 2, 4, 8, 12, 24, 32, 48, 64, 96, 128, 192, 256] {
                    let ac = block.iter().zip(&block[lag..]).map(|(a, b)| a[ch] * b[ch]).sum::<f64>();
                    features.push(ac / norm);
                }
            }
        }
    }
    features
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn probe(p: Point, h: f64) {
    let axes = [
        Contact, Pickup, Hardness, Stiffness, Metal, Register, Loss, Damping, Release, Noise, Scrape, Drive,
        Motion, Double, Octave, Body,
    ];
    // At a face of the box we can only measure an inward difference.
    let mut jac = axes.map(|axis| {
        let lo = p.with(axis, (p.value(axis) - h).max(0.)).unwrap();
        let hi = p.with(axis, (p.value(axis) + h).min(1.)).unwrap();
        let step = hi.value(axis) - lo.value(axis);
        response(hi).iter().zip(response(lo)).map(|(b, a)| (b - a) / step).collect::<Vec<_>>()
    });
    // Column-pivoted modified Gram-Schmidt. A small pivot can reflect
    // cancellation between several controls, even when each is active alone.
    let mut scale = 0.;
    let mut rank = 0;
    let mut order = axes;
    for k in 0..axes.len() {
        let lengths = jac.each_ref().map(|v| dot(v, v).sqrt());
        let i = (k..axes.len()).max_by(|&a, &b| lengths[a].total_cmp(&lengths[b])).unwrap();
        if k == 0 {
            scale = lengths[i];
        }
        if lengths[i] <= scale * 1e-6 {
            break;
        }
        jac.swap(i, k);
        order.swap(i, k);
        let (basis, rest) = jac.split_at_mut(k + 1);
        let q = &mut basis[k];
        for v in q.iter_mut() {
            *v /= lengths[i];
        }
        for col in rest {
            let a = dot(q, col);
            for (x, y) in col.iter_mut().zip(q.iter()) {
                *x -= a * y;
            }
        }
        rank += 1;
    }
    println!("h={h}  pivots={rank}  unresolved={:?}", &order[rank..]);
}

fn main() {
    for (label, p) in [
        ("Guitar", Point::GUITAR),
        ("Guitar toward cowbell", Point::GUITAR.toward(Point::COWBELL, 0.20).unwrap()),
        ("Cowbell", Point::COWBELL),
    ] {
        println!("{label}");
        for h in [0.0001, 0.00005] {
            probe(p, h);
        }
    }
}
