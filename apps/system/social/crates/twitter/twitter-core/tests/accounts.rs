use twitter_core::{Cookies, UserId};

#[test]
fn twid_names_the_signed_in_user() {
    let cookies = [
        ("u%3D1234567890", Some(1_234_567_890)),
        ("\"u=42\"", Some(42)),
        ("v1%3A", None),
    ];
    for (twid, expected) in cookies {
        let mut jar = Cookies::new();
        jar.set("twid", twid);
        assert_eq!(jar.user_id(), expected.map(UserId::new), "{twid}");
    }
}

#[test]
fn signed_in_needs_token_csrf_and_user() {
    let mut jar = Cookies::new();
    jar.set("auth_token", "token");
    assert!(!jar.is_signed_in());
    jar.set("ct0", "csrf");
    jar.set("twid", "u%3D7");
    assert!(jar.is_signed_in());
    jar.set("ct0", "rotated");
    assert_eq!(jar.header(), "auth_token=token; ct0=rotated; twid=u%3D7");
}

#[test]
fn debug_never_prints_values() {
    let mut jar = Cookies::new();
    jar.set("auth_token", "secret-value");
    assert!(!format!("{jar:?}").contains("secret-value"));
}
