use glam::Vec3;
use rikka_spatial_audio::{Error, HrirSet, Hrtf, Measurement, SpatialPlacement, SpatialVoice};

use crate::synthetic::{self, AXES, arrival, ears, energy, impulse, octahedron, render};

const FIXTURE: &str = "tests/data/octahedron.rhrtf";

#[test]
fn reads_the_table_written_by_the_converter() {
    let set = HrirSet::read(FIXTURE).expect("the fixture is a valid table");
    assert_eq!(set.sample_rate(), 48_000);
    assert_eq!(set.triangles(), &octahedron()[..]);
    assert_eq!(set.measurements().len(), AXES.len());
    for (index, (measurement, axis)) in set.measurements().iter().zip(AXES).enumerate() {
        assert_eq!(measurement.direction, axis);
        for (ear, hrir) in [&measurement.left, &measurement.right]
            .into_iter()
            .enumerate()
        {
            assert_eq!(hrir.onset, index as f32 + 0.5 * ear as f32);
            let expected: Vec<f32> = (0..3)
                .map(|tap| (index * 100 + ear * 10 + tap) as f32 + 0.5)
                .collect();
            assert_eq!(hrir.taps, expected);
        }
    }
}

#[test]
fn malformed_tables_are_refused() {
    let bytes = std::fs::read(FIXTURE).expect("the fixture exists");
    let mut foreign = bytes.clone();
    foreign[0] = b'X';
    let mut newer = bytes.clone();
    newer[8] = 2;
    let mut outside = bytes.clone();
    let first_triangle = 12 + 12 + 6 * 20 + 4;
    outside[first_triangle..first_triangle + 4].copy_from_slice(&9_u32.to_le_bytes());
    let cases: [(&str, &[u8]); 5] = [
        ("truncated", &bytes[..bytes.len() - 1]),
        ("trailing", &[bytes.as_slice(), &[0]].concat()),
        ("foreign", &foreign),
        ("newer", &newer),
        ("outside", &outside),
    ];
    for (name, bytes) in cases {
        let result = HrirSet::decode(bytes);
        assert!(
            matches!(result, Err(Error::Decode(_) | Error::HrirSet(_))),
            "{name} table was accepted"
        );
    }
}

#[test]
fn triangulations_that_do_not_cover_the_sphere_once_are_refused() {
    let measurements: Vec<Measurement> = AXES
        .iter()
        .map(|&direction| Measurement {
            direction,
            left: synthetic::response(direction, Vec3::NEG_X),
            right: synthetic::response(direction, Vec3::X),
        })
        .collect();
    let complete = octahedron();
    let open = complete[1..].to_vec();
    let mut clockwise = complete.clone();
    clockwise[0].swap(1, 2);
    let mut doubled = complete.clone();
    doubled.extend(complete.iter().copied());
    for (name, triangles) in [
        ("open", open),
        ("clockwise", clockwise),
        ("doubled", doubled),
    ] {
        let result = HrirSet::new(48_000, measurements.clone(), triangles);
        assert!(
            matches!(result, Err(Error::HrirSet(_))),
            "{name} triangulation was accepted"
        );
    }
    assert!(HrirSet::new(48_000, measurements, complete).is_ok());
}

#[test]
fn shipped_table_renders_plausible_binaural_cues() {
    let folder = std::env::var("RIKKA_HRTF_PATH").expect("the test names the shipped tables");
    let path = std::path::Path::new(&folder).join("sadie-ii-d1.rhrtf");
    let set = HrirSet::read(path).expect("the shipped table is valid");
    assert_eq!(set.sample_rate(), 48_000);
    assert_eq!(set.measurements().len(), 8802);
    let hrtf = Hrtf::new(&set, 48_000).expect("48 kHz is supported");
    assert_eq!(hrtf.taps(), 256);
    let at = |position: Vec3| {
        let placement = SpatialPlacement {
            position,
            ..SpatialPlacement::default()
        };
        ears(&render(
            &mut SpatialVoice::new(Some(hrtf.clone())),
            &impulse(512),
            &placement,
        ))
    };
    let [left, right] = at(Vec3::new(1.0, 0.1, -0.3));
    assert!(energy(&right) > 4.0 * energy(&left));
    assert!(arrival(&right) < arrival(&left));
    let [left, right] = at(Vec3::NEG_Z);
    let balance = energy(&left) / energy(&right);
    assert!((0.5..2.0).contains(&balance), "front balance {balance}");
}
