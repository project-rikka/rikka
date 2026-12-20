use rikka_network::{Eap, Invitation, Profile, Secrets, Security, SecurityProfile, Ssid};

const SECRET: &str = "hunter2-very-secret";

#[test]
fn debug_output_hides_secrets() {
    let profile = Profile {
        security: Some(SecurityProfile {
            security: Security::default(),
            passphrase: Some(SECRET.to_owned()),
        }),
        eap: Some(Eap {
            password: Some(SECRET.to_owned()),
            private_key_password: Some(SECRET.to_owned()),
            ..Eap::default()
        }),
        ..Profile::default()
    };
    let secrets = Secrets {
        passphrase: Some(SECRET.to_owned()),
        password: Some(SECRET.to_owned()),
        private_key_password: Some(SECRET.to_owned()),
    };
    let invitation = Invitation {
        ssid: Ssid::new("home"),
        security: Security::default(),
        passphrase: SECRET.to_owned(),
        hidden: false,
    };
    for shown in [
        format!("{profile:?}"),
        format!("{secrets:?}"),
        format!("{invitation:?}"),
    ] {
        assert!(!shown.contains(SECRET), "{shown}");
        assert!(shown.contains("<redacted>"), "{shown}");
    }
}
