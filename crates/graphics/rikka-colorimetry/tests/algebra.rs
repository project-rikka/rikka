use rikka_colorimetry::{
    BlendSpace, Chromaticity, Description, HdrSpace, Intent, Luminance, Mapping, Matrix3,
    Primaries, TransferFunction, bradford,
};
use rikka_test_property::{Source, check};

use crate::close;

const ROUND_TRIP: f64 = 1.0e-9;
const MATRIX: f64 = 1.0e-9;

fn transfer(source: &mut Source) -> TransferFunction {
    match source.below(5) {
        0 => TransferFunction::Power(source.float(1.0..=3.0)),
        1 => TransferFunction::CompoundPower24,
        2 => TransferFunction::Linear,
        3 => TransferFunction::Pq,
        _ => TransferFunction::Hlg,
    }
}

#[test]
fn transfer_functions_invert_and_stay_monotone_on_the_unit_range() {
    check(
        |source| {
            let transfer = transfer(source);
            let mut pair = [source.float(0.0..=1.0f64), source.float(0.0..=1.0f64)];
            pair.sort_by(f64::total_cmp);
            (transfer, pair)
        },
        |(transfer, [low, high])| {
            for value in [low, high] {
                let back = transfer.decode(transfer.encode(value));
                assert!(
                    close(back, value, ROUND_TRIP),
                    "{value} came back as {back}"
                );
                assert!((0.0..=1.0).contains(&transfer.encode(value)));
            }
            assert!(transfer.encode(low) <= transfer.encode(high));
            assert!(transfer.decode(low) <= transfer.decode(high));
            if matches!(
                transfer,
                TransferFunction::Power(_) | TransferFunction::CompoundPower24
            ) {
                assert_eq!(transfer.encode(-high), -transfer.encode(high));
            }
        },
    );
}

fn chromaticity(source: &mut Source) -> Chromaticity {
    let x: f64 = source.float(0.01..=0.8);
    let y = source.float(0.01..=(0.99 - x).max(0.01));
    Chromaticity::new(x, y)
}

fn primaries(source: &mut Source) -> Primaries {
    match source.chance(0.3) {
        true => source.pick(&[
            Primaries::SRGB,
            Primaries::BT2020,
            Primaries::DCI_P3,
            Primaries::DISPLAY_P3,
            Primaries::ADOBE_RGB,
            Primaries::NTSC,
        ]),
        false => Primaries::new(
            chromaticity(source),
            chromaticity(source),
            chromaticity(source),
            chromaticity(source),
        ),
    }
}

fn assert_identity(matrix: Matrix3, tolerance: f64) {
    assert!(matrix.is_identity(tolerance), "{matrix:?}");
}

fn is_well_conditioned(matrix: Matrix3) -> bool {
    matrix.determinant().abs() > 1.0e-3
}

#[test]
fn primaries_map_white_to_white_and_invert() {
    check(primaries, |primaries| {
        let Some(to_xyz) = primaries
            .to_xyz()
            .filter(|matrix| is_well_conditioned(*matrix))
        else {
            return;
        };
        assert!(primaries.is_valid());
        let white = to_xyz.apply([1.0; 3]);
        for (channel, expected) in white.iter().zip(primaries.white.to_xyz()) {
            assert!(close(*channel, expected, MATRIX * expected.abs().max(1.0)));
        }
        let coefficients = primaries.luminance_coefficients().unwrap();
        assert!(close(coefficients.iter().sum(), 1.0, MATRIX));
        let inverse = to_xyz.inverse().expect("a well conditioned matrix inverts");
        assert_identity(inverse * to_xyz, 1.0e-6);
    });
}

#[test]
fn bradford_carries_one_white_onto_the_other_and_back() {
    check(
        |source| (chromaticity(source), chromaticity(source)),
        |(from, to)| {
            let there = bradford(from, to);
            let mapped = there.apply(from.to_xyz());
            for (channel, expected) in mapped.iter().zip(to.to_xyz()) {
                assert!(close(*channel, expected, 1.0e-6 * expected.abs().max(1.0)));
            }
            assert_identity(bradford(to, from) * there, 1.0e-6);
        },
    );
}

fn description(source: &mut Source) -> Description {
    let base = source.pick(&[
        Description::SRGB,
        Description::BT2100_PQ,
        Description {
            transfer: TransferFunction::Hlg,
            ..Description::BT2100_PQ
        },
        Description {
            primaries: Primaries::DISPLAY_P3,
            ..Description::SRGB
        },
        Description {
            primaries: Primaries::ADOBE_RGB,
            transfer: TransferFunction::CompoundPower24,
            ..Description::SRGB
        },
    ]);
    let reference = source.float(48.0..=400.0);
    Description {
        luminance: Luminance {
            min: 0.0,
            max: source.float(reference..=10_000.0),
            reference,
        },
        max_cll: source.bool().then(|| source.float(100.0..=10_000.0)),
        ..base
    }
}

fn target(source: &mut Source) -> BlendSpace {
    match source.bool() {
        true => BlendSpace::Sdr,
        false => {
            let reference = source.float(80.0..=400.0);
            BlendSpace::Hdr(HdrSpace {
                reference,
                peak: source.float(reference..=4000.0),
            })
        }
    }
}

#[test]
fn mappings_stay_finite_and_inside_their_target_range() {
    check(
        |source| {
            let rgb = [
                source.float(0.0..=1.0f64),
                source.float(0.0..=1.0f64),
                source.float(0.0..=1.0f64),
            ];
            (
                description(source),
                source.pick(&[Intent::Perceptual, Intent::Relative]),
                target(source),
                rgb,
            )
        },
        |(description, intent, target, rgb)| {
            let mapping = Mapping::new(&description, intent, &target).expect("presets map");
            let mapped = mapping.apply(rgb);
            for channel in mapped {
                assert!(channel.is_finite() && channel >= 0.0, "{mapped:?}");
                if target == BlendSpace::Sdr {
                    assert!(channel <= 1.0, "{mapped:?}");
                }
            }
            if mapping.is_identity() {
                for (channel, input) in mapped.iter().zip(rgb) {
                    assert!(close(*channel, input, 1.0e-6), "{mapped:?} from {rgb:?}");
                }
            }
        },
    );
}
