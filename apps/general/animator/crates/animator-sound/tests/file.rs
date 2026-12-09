use animator_prop::Anchor;
use animator_sound::{
    Arrangement, ArrangementFile, Attenuation, ClipEdge, DistanceModel, Error, Fade, FadeShape,
    Placement, Rendering, Result, SoundKey, SoundSetting, Source, Stereo, scene_attenuation,
};
use rikka_mmd::VmdCurve;

use crate::support::{clip, placed};

fn arranged() -> Arrangement {
    let mut arrangement = Arrangement::default();
    arrangement.set_rendering(Rendering::Headphones);
    let music = arrangement.add_track("Music");
    let voice = arrangement.add_track("Voice");
    placed(
        &mut arrangement,
        music,
        clip("song", 0.5, 3.0, 20.0)
            .with_gain(-3.0)
            .with_fade(ClipEdge::Start, Fade::new(1.5, FadeShape::EqualPower))
            .with_fade(ClipEdge::End, Fade::new(2.0, FadeShape::SCurve)),
    );
    placed(&mut arrangement, music, clip("song", 30.0, 40.0, 5.0));
    placed(&mut arrangement, voice, clip("line", 2.0, 0.0, 4.0));
    arrangement.set_solo(voice, true).expect("solos");
    arrangement
        .set_placement(
            voice,
            Placement::default().to_spatial(Source::Bone(Anchor {
                figure: "Miku".to_owned(),
                bone: "頭".to_owned(),
            })),
        )
        .expect("places");
    let automation = arrangement.automation_mut(music).expect("music");
    automation.levels.pan = 0.25;
    automation.tracks_mut().insert(SoundKey {
        setting: SoundSetting::Volume,
        frame: 12,
        value: -9.0,
        curve: VmdCurve {
            first: (64, 3),
            second: (90, 127),
        },
    });
    arrangement
}

fn edited(change: impl FnOnce(&mut serde_json::Value)) -> Result<Arrangement> {
    let mut text =
        serde_json::to_value(ArrangementFile::from_arrangement(&arranged())).expect("writes");
    change(&mut text);
    let file: ArrangementFile = serde_json::from_value(text).expect("well formed");
    file.arrangement()
}

#[test]
fn arrangement_round_trips() {
    let arrangement = arranged();
    let file = ArrangementFile::from_arrangement(&arrangement);
    let text = serde_json::to_string(&file).expect("writes");
    assert!(text.contains(r#""mode":"spatial""#), "{text}");
    assert!(text.contains(r#""shape":"s_curve""#), "{text}");
    let back: ArrangementFile = serde_json::from_str(&text).expect("reads");
    let loaded = back.arrangement().expect("an arrangement");
    assert_eq!(ArrangementFile::from_arrangement(&loaded), file);
    assert_eq!(loaded.rendering(), Rendering::Headphones);
    assert_eq!(loaded.end(), arrangement.end());
    assert_eq!(
        loaded.tracks()[0].automation(),
        arrangement.tracks()[0].automation()
    );
}

#[test]
fn rejects_invalid_arrangements() {
    let overlap = edited(|text| text["tracks"][0]["clips"][1]["start"] = 10.0.into());
    assert!(matches!(overlap, Err(Error::Overlap(name)) if name == "Music"));
    let unknown = edited(|text| text["tracks"][0]["keys"][0]["setting"] = "reverb".into());
    assert!(matches!(unknown, Err(Error::UnknownSetting(id)) if id == "reverb"));
    let loud = edited(|text| text["tracks"][0]["keys"][0]["value"] = 40.0.into());
    assert!(matches!(loud, Err(Error::InvalidKey { frame: 12, .. })));
    let level = edited(|text| text["tracks"][0]["levels"]["pan"] = 2.0.into());
    assert!(matches!(level, Err(Error::OutOfRange(id)) if id == "pan"));
    let far = edited(|text| {
        text["tracks"][1]["placement"]["attenuation"]["maximum"] = 0.5.into();
    });
    assert!(matches!(far, Err(Error::InvalidPlacement)));
    let long = edited(|text| text["tracks"][1]["clips"][0]["length"] = 200.0.into());
    assert!(matches!(long, Err(Error::OutsideMedia)));
    let linear = Attenuation::new(DistanceModel::Linear, 1.0, 100.0, 1.0).expect("valid");
    assert!(
        Placement::Stereo(Stereo {
            attenuation: linear
        })
        .is_valid()
    );
    let unbounded = Placement::Stereo(Stereo {
        attenuation: Attenuation::DEFAULT,
    });
    assert!(!unbounded.is_valid());
    assert_eq!(scene_attenuation().maximum_distance(), 100.0);
}
