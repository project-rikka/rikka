use rikka_proton_pgp::{Clock, LockedKey, Pgp, PublicKey};
use rikka_test_property::Property;

#[test]
fn damaged_mail_never_panics() {
    let pgp = Pgp::with_clock(Clock::fixed(1_700_000_000));
    let key = pgp
        .generate_key()
        .user_id("Rikka Test", "test@proton.me")
        .generate()
        .unwrap();
    let message = pgp
        .encrypt()
        .to(key.public_key())
        .signed_by(key.clone())
        .message(b"hello proton")
        .unwrap();
    let detached = pgp.sign().with_key(key.clone()).detached(b"body").unwrap();
    let inline = pgp.sign().with_key(key.clone()).inline(b"body").unwrap();
    let public = key.public_key().export_armored().unwrap();
    Property::new().cases(512).check(
        |source| {
            (
                source.damage(&message),
                source.damage(&detached),
                source.damage(&inline),
                source.damage(public.as_bytes()),
            )
        },
        |(message, detached, inline, public)| {
            let _ = pgp
                .decrypt()
                .with_key(key.clone())
                .verified_by(key.public_key())
                .message(&message.0);
            let verified = pgp
                .verify()
                .with_key(key.public_key())
                .detached(b"another body", &detached.0);
            assert!(!verified.is_valid());
            let _ = pgp.verify().with_key(key.public_key()).inline(&inline.0);
            let _ = PublicKey::import(&public.0);
            let _ = LockedKey::import(&public.0);
        },
    );
}
