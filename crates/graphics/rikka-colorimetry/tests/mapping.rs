use rikka_colorimetry::{
    BlendSpace, Description, HdrSpace, Intent, Luminance, Mapping, PQ_PEAK, Primaries,
    TransferFunction,
};

use crate::close;

const HDR: BlendSpace = BlendSpace::Hdr(HdrSpace {
    reference: 203.0,
    peak: 1000.0,
});

fn pq(nits: f64) -> f64 {
    TransferFunction::Pq.encode(nits / PQ_PEAK)
}

fn grey(value: f64) -> [f64; 3] {
    [value; 3]
}

fn pq_mastered(peak: f64) -> Description {
    Description {
        max_cll: Some(peak),
        ..Description::BT2100_PQ
    }
}

fn hlg() -> Description {
    Description {
        transfer: TransferFunction::Hlg,
        luminance: Luminance {
            min: 0.005,
            max: 1000.0,
            reference: 203.0,
        },
        ..Description::BT2100_PQ
    }
}

#[test]
fn reference_white_lands_on_the_output_reference() {
    let cases = [
        (Description::SRGB, grey(1.0), HDR, 1.0),
        (Description::SRGB, grey(0.5), HDR, 0.217_638),
        (pq_mastered(1000.0), grey(pq(203.0)), HDR, 1.0),
        (pq_mastered(1000.0), grey(pq(406.0)), HDR, 2.0),
        (hlg(), grey(0.75), HDR, 1.0),
        (pq_mastered(203.0), grey(pq(203.0)), BlendSpace::Sdr, 1.0),
    ];
    for (description, encoded, space, expected) in cases {
        let mapped = Mapping::new(&description, Intent::Perceptual, &space)
            .unwrap()
            .apply(encoded);
        for channel in mapped {
            assert!(
                close(channel, expected, 2.0e-3),
                "{:?} {encoded:?} on {space:?} maps to {mapped:?}, not {expected}",
                description.transfer
            );
        }
    }
}

#[test]
fn hdr_peak_reaches_sdr_white_and_shadows_pass_unchanged() {
    let mapping = Mapping::new(&pq_mastered(1000.0), Intent::Perceptual, &BlendSpace::Sdr).unwrap();
    let peak = mapping.apply(grey(pq(1000.0)));
    assert!(close(peak[0], 1.0, 1.0e-6), "{peak:?}");
    let shadow = mapping.apply(grey(pq(20.0)));
    let unmapped = TransferFunction::GAMMA22.encode(20.0 / 203.0);
    assert!(close(shadow[0], unmapped, 1.0e-6), "{shadow:?}");
    let white = mapping.apply(grey(pq(203.0)))[0];
    assert!(white < 1.0 && white > 0.8, "{white}");
}

#[test]
fn display_p3_on_sdr_clips_out_of_gamut_green() {
    let display_p3 = Description {
        primaries: Primaries::DISPLAY_P3,
        ..Description::SRGB
    };
    let green = Mapping::new(&display_p3, Intent::Perceptual, &BlendSpace::Sdr)
        .unwrap()
        .apply([0.0, 1.0, 0.0]);
    assert_eq!(green[0], 0.0);
    assert!(close(green[1], 1.0, 1.0e-9));
    assert_eq!(green[2], 0.0);
}
