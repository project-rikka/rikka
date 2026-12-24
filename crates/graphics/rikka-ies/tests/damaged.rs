use rikka_ies::IesProfile;
use rikka_test_property::Property;

use crate::profile::BILATERAL;

#[test]
fn damaged_profiles_never_panic() {
    Property::new().cases(1024).check(
        |source| {
            let text = source.damage_text(BILATERAL).0;
            (text, source.any_float::<f32>(), source.any_float::<f32>())
        },
        |(text, vertical, horizontal)| {
            if let Ok(profile) = IesProfile::parse(&text) {
                let _ = profile.candela(vertical, horizontal);
            }
        },
    );
}
