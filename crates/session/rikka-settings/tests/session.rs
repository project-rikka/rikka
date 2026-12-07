use rikka_settings::Value;
use rikka_settings::session::color_picker::{Activation, Format};
use rikka_settings::session::displays::{self, Mode, Position};
use rikka_settings::session::night_light::{ClockTime, Place};
use rikka_settings::session::{
    animation, appearance, capture, clipboard, color_picker, emoji, ime, language, network,
    night_light, notifications, pointer, power, remote, replay, translate, weather, windows,
};
use rikka_types::Transform;

#[test]
fn desktop_domains_are_consistent() {
    for (schema, named) in [
        (animation::schema(), animation::DOMAIN),
        (appearance::schema(), appearance::DOMAIN),
        (capture::schema(), capture::DOMAIN),
        (clipboard::schema(), clipboard::DOMAIN),
        (color_picker::schema(), color_picker::DOMAIN),
        (emoji::schema::<Activation>(), emoji::DOMAIN),
        (ime::schema(), ime::DOMAIN),
        (language::schema(), language::DOMAIN),
        (network::schema(), network::DOMAIN),
        (night_light::schema(), night_light::DOMAIN),
        (notifications::schema(), notifications::DOMAIN),
        (pointer::schema(), pointer::DOMAIN),
        (power::schema(), power::DOMAIN),
        (remote::schema(), remote::DOMAIN),
        (replay::schema(), replay::DOMAIN),
        (
            translate::schema::<Activation>(["high".to_owned()]),
            translate::DOMAIN,
        ),
        (weather::schema(), weather::DOMAIN),
        (windows::schema(), windows::DOMAIN),
    ] {
        assert_eq!(
            schema.validate().expect("domain should be valid").as_str(),
            named
        );
    }
}

#[test]
fn night_light_times_and_places_round_trip_and_reject_invalid() {
    assert_eq!(
        ClockTime::parse("07:05"),
        Some(ClockTime { hour: 7, minute: 5 })
    );
    assert_eq!(ClockTime { hour: 7, minute: 5 }.to_string(), "07:05");
    assert_eq!(ClockTime::from_minutes(24 * 60 + 61).to_string(), "01:01");
    for refused in ["24:00", "7:60", "noon", ""] {
        assert_eq!(ClockTime::parse(refused), None, "{refused}");
    }

    let place = Place::parse("35.69, 139.69").expect("a place");
    assert_eq!(place.to_string(), "35.69,139.69");
    assert_eq!(Place::parse("91,0"), None);

    let schema = night_light::schema();
    let from = schema.key_named(night_light::FROM).expect("from key");
    assert!(from.accepts(Value::String("21:30".into())).is_ok());
    assert!(from.accepts(Value::String("25:00".into())).is_err());
    let location = schema
        .key_named(night_light::LOCATION)
        .expect("location key");
    assert!(location.accepts(Value::String(String::new())).is_ok());
    assert!(location.accepts(Value::String("north".into())).is_err());
}

#[test]
fn color_formats_round_trip_and_reject_invalid() {
    let schema = color_picker::schema();
    let formats = schema
        .key_named(color_picker::FORMATS)
        .expect("formats key should exist");
    assert_eq!(
        color_picker::formats(formats.default_value()),
        color_picker::built_in_formats()
    );

    let custom = [Format::new("Flutter", "Color(0xFF%ReX%GrX%BlX)")];
    let encoded = color_picker::formats_value(&custom);
    assert_eq!(color_picker::formats(&encoded), custom);
    assert!(formats.accepts(encoded).is_ok());

    for refused in [
        vec![Format::new("Twin", "%Re"), Format::new("Twin", "%Gr")],
        vec![Format::new("Twin", "%Re"), Format::new("Twin ", "%Gr")],
        vec![Format::new(" ", "%Re")],
    ] {
        assert!(
            formats
                .accepts(color_picker::formats_value(&refused))
                .is_err()
        );
    }
    assert!(formats.accepts(Value::String("HEX".to_owned())).is_err());
}

#[test]
fn display_values_round_trip_their_text() {
    for (text, width, height, refresh) in [
        ("3840x2160@59.997", 3840, 2160, 59_997),
        ("2560x1440@143.912", 2560, 1440, 143_912),
        ("1920x1080@60.000", 1920, 1080, 60_000),
    ] {
        let mode = Mode::parse(text).expect("the session's own spelling");
        assert_eq!(
            mode,
            Mode {
                width,
                height,
                refresh
            }
        );
        assert_eq!(mode.to_string(), text);
    }
    let modes = Mode::parse_all("3840x2160@59.997;nonsense;1920x1080@-60;1920x1080@60.000");
    assert_eq!(displays::listed(modes), "3840x2160@59.997;1920x1080@60.000");

    let position = Position { x: -1920, y: 40 };
    assert_eq!(Position::parse(&position.to_string()), Some(position));
    assert_eq!(Position::parse("12"), None);

    for transform in Transform::ALL {
        let name = displays::transform_name(transform);
        assert_eq!(displays::transform_named(name), Some(transform));
    }
    assert_eq!(
        displays::transform_named("flipped-90"),
        Some(Transform::Flipped90)
    );
    assert_eq!(displays::transform_named("sideways"), None);
}
