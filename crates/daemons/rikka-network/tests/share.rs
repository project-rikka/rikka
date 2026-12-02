use rikka_network::{Invitation, Security, Ssid};

fn invitation(name: &str, security: Security, passphrase: &str, hidden: bool) -> Invitation {
    Invitation {
        ssid: Ssid::from(name),
        security,
        passphrase: passphrase.to_owned(),
        hidden,
    }
}

#[test]
fn share_qr_payload_matches_camera_format() {
    for (shared, encoded) in [
        (
            invitation("Rikka", Security::Personal, "hunter2", false),
            "WIFI:T:WPA;S:Rikka;P:hunter2;;",
        ),
        (
            invitation("Guests", Security::Open, "", true),
            "WIFI:T:nopass;S:Guests;H:true;;",
        ),
        (
            invitation("a;b", Security::Wpa3Personal, "c:d\\e", false),
            "WIFI:T:SAE;S:a\\;b;P:c\\:d\\\\e;;",
        ),
        (
            invitation("cafe", Security::Personal, "abc", false),
            "WIFI:T:WPA;S:\"cafe\";P:abc;;",
        ),
    ] {
        assert_eq!(shared.to_string(), encoded);
        assert_eq!(
            encoded.parse::<Invitation>().ok(),
            Some(shared),
            "{encoded}"
        );
    }
}

#[test]
fn rejects_unjoinable_codes() {
    for input in [
        "https://example.com",
        "WIFI:T:WPA;P:nameless;;",
        "WIFI:T:WPA;S:Locked;;",
        "WIFI:T:ROT13;S:Odd;P:x;;",
        "WIFI:S:this name is far longer than thirty-two bytes;;",
    ] {
        assert!(input.parse::<Invitation>().is_err(), "{input}");
    }
}
