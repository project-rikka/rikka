use animator_sheet::{GroupKind, Lane, Sheet};
use animator_sound::{Arrangement, Placement, SoundKey, SoundSetting, Source};
use rikka_mmd::VmdCurve;

#[test]
fn sound_sheet_lists_the_placement_settings_and_keyed_ones() {
    let mut arrangement = Arrangement::default();
    let track = arrangement.add_track("Voice");
    arrangement
        .automation_mut(track)
        .expect("track")
        .tracks_mut()
        .insert(SoundKey {
            setting: SoundSetting::Pan,
            frame: 24,
            value: 0.5,
            curve: VmdCurve::LINEAR,
        });
    let lanes = |arrangement: &Arrangement| -> Vec<(Lane, Vec<u32>)> {
        let sheet = Sheet::sound(arrangement.track(track).expect("track"));
        assert_eq!(sheet.groups().len(), 1);
        assert_eq!(sheet.groups()[0].kind, GroupKind::Sound);
        sheet.groups()[0]
            .tracks
            .iter()
            .map(|row| (row.lane.clone(), row.keys.clone()))
            .collect()
    };
    let stereo = [
        SoundSetting::Volume,
        SoundSetting::Pan,
        SoundSetting::Distance,
    ];
    assert_eq!(
        lanes(&arrangement),
        stereo
            .map(|setting| {
                let keys = match setting {
                    SoundSetting::Pan => vec![24],
                    _ => Vec::new(),
                };
                (Lane::Sound(setting), keys)
            })
            .to_vec()
    );
    arrangement
        .set_placement(track, Placement::default().to_spatial(Source::Free))
        .expect("places");
    let shown: Vec<Lane> = lanes(&arrangement)
        .into_iter()
        .map(|(lane, _)| lane)
        .collect();
    assert_eq!(
        shown,
        [
            SoundSetting::Volume,
            SoundSetting::Pan,
            SoundSetting::X,
            SoundSetting::Y,
            SoundSetting::Z
        ]
        .map(Lane::Sound),
        "a keyed setting stays listed in either mode"
    );
}
