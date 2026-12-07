use rikka_compositor::Extent;
use rikka_session::night_light::{self, Status};
use rikka_settings::seam::protocol;
use rikka_settings::session::night_light::{DOMAIN, SCHEDULE};
use serde::de::IgnoredAny;

use crate::common::Harness;
use crate::common::shortcuts::Announced;

const EXTENT: Extent = Extent {
    width: 320,
    height: 240,
};

const ALWAYS_WARM: [(&str, &str); 1] = [(DOMAIN, "schedule = \"always\"\ntemperature = 3000\n")];

#[test]
fn night_light_follows_its_settings_and_names_displays_it_cannot_warm() {
    let harness = Harness::full(EXTENT, &ALWAYS_WARM);
    let (mut announced, status): (Announced, Status) =
        Announced::subscribe(night_light::PROTOCOL.method(night_light::STATE));
    assert_eq!(status.kelvin, 3000);
    assert_eq!(status.night, None);
    assert!(!status.awaiting_location);
    assert_eq!(status.untinted, ["Rikka Headless (headless-0)"]);

    harness.ask::<IgnoredAny>(protocol::set(DOMAIN, SCHEDULE, "custom"));
    let custom = announced.until(
        night_light::CAPABILITY,
        night_light::CHANGED,
        "tonight's span with custom times",
        |status: &Status| status.night.is_some(),
    );
    let night = custom.night.unwrap();
    assert!(night.starts < night.ends);

    harness.ask::<IgnoredAny>(protocol::set(DOMAIN, SCHEDULE, "off"));
    announced.until(
        night_light::CAPABILITY,
        night_light::CHANGED,
        "neutral colour once night light is off",
        |status: &Status| status.kelvin == 6500 && status.night.is_none(),
    );
}
