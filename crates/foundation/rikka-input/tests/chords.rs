use rikka_input::{Chord, Error};
use rikka_types::{Key, Modifiers};

fn chord(text: &str) -> Chord {
    text.parse().expect("the test spells its own chords")
}

#[test]
fn chord_round_trips_text() {
    for text in [
        "Ctrl+Alt+Backspace",
        "Super+Q",
        "Super+Shift+Q",
        "Super+Return",
        "F5",
        "Ctrl+Shift+F12",
        "Up",
        "Ctrl++",
        "Space",
        "VolumeUp",
        "Shift+BrightnessDown",
        "MicMute",
        "KbdLight",
        "NextTrack",
    ] {
        let parsed = chord(text);
        let printed = parsed.to_string();
        assert_eq!(
            printed.parse::<Chord>(),
            Ok(parsed),
            "{text} printed as {printed}"
        );
    }
    assert_eq!(chord("shift+ctrl+t").to_string(), "Ctrl+Shift+T");
    assert_eq!(chord("arrowup").to_string(), "Up");
    assert_eq!(chord("Win+Q"), chord("Super+q"));
    assert_eq!(chord("Super+Return"), chord("super+enter"));
    assert_eq!(chord("MediaPlayPause").to_string(), "PlayPause");
    assert_eq!(chord("audiovolumemute").key(), Key::AudioVolumeMute);
}

#[test]
fn invalid_chord_reports_reason() {
    assert_eq!("".parse::<Chord>(), Err(Error::EmptyChord));
    assert_eq!(
        "Hyper+Q".parse::<Chord>(),
        Err(Error::UnknownModifier("Hyper".to_owned()))
    );
    assert_eq!(
        "Ctrl+Nonsense".parse::<Chord>(),
        Err(Error::UnknownKey("Nonsense".to_owned()))
    );
    assert_eq!(
        "Ctrl+Ctrl+C".parse::<Chord>(),
        Err(Error::RepeatedModifier("Ctrl".to_owned()))
    );
    assert_eq!(
        "F0".parse::<Chord>(),
        Err(Error::UnknownKey("F0".to_owned()))
    );
}

#[test]
fn chord_ignores_case_matches_modifiers_exactly() {
    let plain = Chord::new(Modifiers::LOGO, Key::Char('q'));
    let shifted = Chord::new(Modifiers::LOGO | Modifiers::SHIFT, Key::Char('q'));
    assert_eq!(Chord::new(Modifiers::LOGO, Key::Char('Q')), plain);
    assert!(plain.matches(Modifiers::LOGO, Key::Char('Q')));
    assert!(!plain.matches(Modifiers::LOGO | Modifiers::SHIFT, Key::Char('Q')));
    assert!(shifted.matches(Modifiers::LOGO | Modifiers::SHIFT, Key::Char('Q')));

    let quit = Chord::new(Modifiers::CONTROL | Modifiers::ALT, Key::Backspace);
    assert!(!quit.matches(Modifiers::CONTROL, Key::Backspace));
    assert!(!quit.matches(
        Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT,
        Key::Backspace
    ));
}
