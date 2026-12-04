use std::collections::HashMap;

use glam::Vec3;
use rikka_spatial_audio::{
    Hrir, HrirSet, Hrtf, Input, Measurement, SpatialPlacement, SpatialVoice,
};

pub(crate) const RATE: u32 = 48_000;

pub(crate) const TAPS: usize = 64;

const SUBDIVISIONS: usize = 2;

pub(crate) const AXES: [Vec3; 6] = [
    Vec3::X,
    Vec3::NEG_X,
    Vec3::Y,
    Vec3::NEG_Y,
    Vec3::Z,
    Vec3::NEG_Z,
];

pub(crate) fn octahedron() -> Vec<[u32; 3]> {
    let mut triangles = Vec::new();
    for x in [0, 1] {
        for y in [2, 3] {
            for z in [4, 5] {
                let positive = [x, y, z].iter().filter(|&&axis| axis % 2 == 1).count() % 2 == 0;
                triangles.push(if positive { [x, y, z] } else { [x, z, y] });
            }
        }
    }
    triangles
}

pub(crate) fn sphere() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut vertices = AXES.to_vec();
    let mut triangles = octahedron();
    for _ in 0..SUBDIVISIONS {
        let mut midpoints = HashMap::new();
        let mut midpoint = |a: u32, b: u32, vertices: &mut Vec<Vec3>| {
            *midpoints.entry((a.min(b), a.max(b))).or_insert_with(|| {
                vertices.push((vertices[a as usize] + vertices[b as usize]).normalize());
                vertices.len() as u32 - 1
            })
        };
        let mut finer = Vec::with_capacity(triangles.len() * 4);
        for [a, b, c] in triangles {
            let ab = midpoint(a, b, &mut vertices);
            let bc = midpoint(b, c, &mut vertices);
            let ca = midpoint(c, a, &mut vertices);
            finer.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        triangles = finer;
    }
    (vertices, triangles)
}

pub(crate) fn response(direction: Vec3, ear: Vec3) -> Hrir {
    let facing = direction.dot(ear);
    let onset = (20.0 + 10.0 * (1.0 - facing)).round();
    let level = 0.5 + 0.4 * facing;
    let mut taps = vec![0.0; TAPS];
    let at = onset as usize;
    taps[at] = level;
    taps[at + 3] = -0.2 * level;
    taps[at + 7] = 0.05 * level;
    Hrir { onset, taps }
}

pub(crate) fn head() -> HrirSet {
    let (directions, triangles) = sphere();
    let measurements = directions
        .into_iter()
        .map(|direction| Measurement {
            direction,
            left: response(direction, Vec3::NEG_X),
            right: response(direction, Vec3::X),
        })
        .collect();
    HrirSet::new(RATE, measurements, triangles).expect("the synthetic head is a valid HRIR set")
}

pub(crate) fn hrtf() -> Hrtf {
    Hrtf::new(&head(), RATE).expect("48 kHz is supported")
}

pub(crate) fn impulse(frames: usize) -> Vec<f32> {
    let mut samples = vec![0.0; frames];
    samples[0] = 1.0;
    samples
}

pub(crate) fn noise(frames: usize) -> Vec<f32> {
    let mut state = 0x2545_f491_u32;
    (0..frames)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32 * 2.0 - 1.0
        })
        .collect()
}

pub(crate) fn render(
    voice: &mut SpatialVoice,
    input: &[f32],
    placement: &SpatialPlacement,
) -> Vec<f32> {
    let mut output = vec![0.0; input.len() * 2];
    voice.mix(Input::Mono(input), &mut output, placement);
    output
}

pub(crate) fn ears(interleaved: &[f32]) -> [Vec<f32>; 2] {
    [0, 1].map(|ear| interleaved.iter().skip(ear).step_by(2).copied().collect())
}

pub(crate) fn energy(samples: &[f32]) -> f32 {
    samples.iter().map(|sample| sample * sample).sum()
}

pub(crate) fn arrival(samples: &[f32]) -> usize {
    let peak = samples
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    samples
        .iter()
        .position(|sample| sample.abs() >= 0.1 * peak)
        .expect("the response is not silent")
}

pub(crate) fn largest_step(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max)
}
