use std::f32::consts::PI;

use rikka_ies::{Edition, IesError, IesProfile, Symmetry};

pub(crate) const BILATERAL: &str = "IESNA:LM-63-2002
[TEST] 1234
[MANUFAC] Rikka
[LUMINAIRE] Test luminaire
[MORE] second line
TILT=NONE
1 -1 2.0 5 3
1 2 0.3 0.6 0.1
1.0 1.0 40
0 22.5 45 67.5 90
0 90 180
100 90 70 40 0
100 80 50 20 0
100,60,30,10,0
";

fn parsed(text: &str) -> IesProfile {
    IesProfile::parse(text.as_bytes()).unwrap_or_else(|error| panic!("{error}: {text}"))
}

#[test]
fn reads_the_tabulated_candela_scaled_by_the_multiplier() {
    let profile = parsed(BILATERAL);
    assert_eq!(profile.edition(), Edition::Lm2002);
    assert_eq!(profile.symmetry(), Symmetry::Bilateral);
    assert_eq!(profile.vertical_angles(), [0.0, 22.5, 45.0, 67.5, 90.0]);
    assert_eq!(profile.horizontal_angles(), [0.0, 90.0, 180.0]);
    assert_eq!(profile.tabulated(1, 2), Some(100.0));
    assert_eq!(profile.tabulated(2, 3), Some(20.0));
    assert_eq!(profile.tabulated(3, 0), None);
    assert_eq!(profile.peak_candela(), 200.0);
    assert_eq!(profile.lamp_lumens(), None);
    assert_eq!(profile.input_watts(), 40.0);
    assert_eq!(
        profile.keyword("luminaire"),
        Some("Test luminaire\nsecond line")
    );
    let cases = [
        (45.0, 90.0, 100.0),
        (45.0, 270.0, 100.0),
        (45.0, 45.0, 120.0),
        (33.75, 0.0, 160.0),
        (45.0, 135.0, 80.0),
        (90.0, 30.0, 0.0),
        (120.0, 0.0, 0.0),
    ];
    for (vertical, horizontal, expected) in cases {
        let candela = profile.candela(vertical, horizontal);
        assert!(
            (candela - expected).abs() < 1e-3,
            "({vertical}°, {horizontal}°) gives {candela}, not {expected}"
        );
    }
}

#[test]
fn lambertian_profile_integrates_to_pi_times_its_peak() {
    let vertical: Vec<f32> = (0..=36).map(|step| step as f32 * 2.5).collect();
    let values: Vec<String> = vertical
        .iter()
        .map(|angle| (1000.0 * angle.to_radians().cos()).max(0.0).to_string())
        .collect();
    let angles: Vec<String> = vertical.iter().map(f32::to_string).collect();
    let text = format!(
        "IES:LM-63-2019\nTILT=NONE\n1 -1 1 {} 1 1 2 0 0 0\n1 1 10\n{}\n0\n{}\n",
        vertical.len(),
        angles.join(" "),
        values.join(" ")
    );
    let profile = parsed(&text);
    let steps = 7200;
    let step = PI / steps as f32;
    let flux: f32 = (0..steps)
        .map(|index| {
            let theta = (index as f32 + 0.5) * step;
            profile.candela(theta.to_degrees(), 0.0) * theta.sin() * step
        })
        .sum::<f32>()
        * 2.0
        * PI;
    let expected = PI * 1000.0;
    assert!(
        (flux - expected).abs() < expected * 2e-3,
        "flux {flux} lm, expected {expected}"
    );
}

#[test]
fn malformed_profiles_are_refused() {
    let base = "IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 3 1 1 2 0 0 0\n1 1 1\n0 45 90\n0\n";
    let cases = [
        ("IESNA:LM-63-2002\n[TEST] x\n", IesError::MissingTilt),
        (
            "IESNA:LM-63-2002\nTILT=INCLUDE\n",
            IesError::Tilt("INCLUDE".into()),
        ),
        (
            "IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 3 1 2 2 0 0 0\n1 1 1\n",
            IesError::PhotometricType(2),
        ),
        (
            &format!("{base}10 5\n"),
            IesError::Truncated("candela values"),
        ),
        (
            "IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 3 1 1 2 0 0 0\n1 1 1\n0 90 45\n0\n1 1 1\n",
            IesError::Angles {
                what: "vertical",
                reason: "not ascending",
            },
        ),
        (
            "IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 2 2 1 2 0 0 0\n1 1 1\n0 90\n0 120\n1 1 1 1\n",
            IesError::Angles {
                what: "horizontal",
                reason: "type C runs 0–90, 0–180, 0–360 or 90–270",
            },
        ),
        (
            &format!("{base}10 five 0\n"),
            IesError::Number {
                what: "candela values",
                token: "five".into(),
            },
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(
            IesProfile::parse(text.as_bytes()),
            Err(expected.clone()),
            "{text}"
        );
    }
}

#[test]
fn angle_counts_whose_product_overflows_32_bits_are_refused() {
    const COUNT: u32 = 1 << 16;
    let spread = |span: f32| {
        (0..COUNT)
            .map(|index| (span * index as f32 / (COUNT - 1) as f32).to_string())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let text = format!(
        "IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 {COUNT} {COUNT} 1 2 0 0 0\n1 1 1\n{}\n{}\n1 2 3\n",
        spread(180.0),
        spread(360.0)
    );
    assert_eq!(
        IesProfile::parse(text.as_bytes()),
        Err(IesError::Truncated("candela values"))
    );
}
