use windows_settings::{Error, Gamescope, LaunchSettings, Resolution, Sharpness};

#[test]
fn environment_names_are_checked() {
    let cases = [
        ("DXVK_ASYNC", Ok(())),
        ("_private1", Ok(())),
        ("1ABC", Err(Error::VariableName("1ABC".into()))),
        ("A-B", Err(Error::VariableName("A-B".into()))),
        ("", Err(Error::VariableName(String::new()))),
        (
            "PROTON_ENABLE_WAYLAND",
            Err(Error::ManagedVariable("PROTON_ENABLE_WAYLAND".into())),
        ),
        (
            "STEAM_COMPAT_DATA_PATH",
            Err(Error::ManagedVariable("STEAM_COMPAT_DATA_PATH".into())),
        ),
    ];
    for (name, expected) in cases {
        let mut settings = LaunchSettings::default();
        settings.environment.insert(name.into(), "1".into());
        assert_eq!(settings.validate(), expected, "{name}");
    }
}

#[test]
fn ranges_are_enforced() {
    assert_eq!(
        Resolution::new(0, 1080),
        Err(Error::Resolution {
            width: 0,
            height: 1080
        })
    );
    assert!(Resolution::new(3840, 2160).is_ok());
    assert_eq!(Sharpness::new(21), Err(Error::Sharpness(21)));
    let mut settings = LaunchSettings {
        gamescope: Some(Gamescope {
            frame_limit: Some(0),
            ..Gamescope::default()
        }),
        ..LaunchSettings::default()
    };
    assert_eq!(settings.validate(), Err(Error::FrameLimit(0)));
    settings.gamescope = Some(Gamescope {
        frame_limit: Some(144),
        ..Gamescope::default()
    });
    assert_eq!(settings.validate(), Ok(()));
}

#[test]
fn invalid_values_fail_to_deserialize() {
    let settings = LaunchSettings {
        gamescope: Some(Gamescope {
            output: Some(Resolution::new(2560, 1440).unwrap()),
            ..Gamescope::default()
        }),
        ..LaunchSettings::default()
    };
    let json = serde_json::to_string(&settings).unwrap();
    assert_eq!(
        serde_json::from_str::<LaunchSettings>(&json).unwrap(),
        settings
    );
    let broken = json.replace("[2560,1440]", "[0,1440]");
    assert!(serde_json::from_str::<LaunchSettings>(&broken).is_err());
}
