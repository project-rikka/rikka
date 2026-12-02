use rikka_proton_contacts::{
    ApiKey, ApiKeys, CanonicalScheme, EmailPreferences, KtAvailability, KtStatus, KtVerification,
    MailDefaults, MessageIntent, MimeType, PackageScheme, PgpScheme, PinnedKeys, PreferenceError,
    Recipient, VerificationKeys, canonical_email, canonical_email_by_guess,
    canonical_internal_email, encryption_preferences,
};
use rikka_proton_pgp::{Pgp, PublicKey};

use rikka_test_proton::new_key;

const VALID: i32 = 3;
const COMPROMISED: i32 = 2;

struct Case {
    name: &'static str,
    api: ApiKeys,
    pinned: PinnedKeys,
    intent: MessageIntent,
    scheme: PackageScheme,
    mime_type: MimeType,
    encrypt: bool,
    key_pinned: bool,
    error: Option<PreferenceError>,
}

fn pinned(
    keys: Vec<PublicKey>,
    encrypt: Option<bool>,
    sign: Option<bool>,
    scheme: Option<PgpScheme>,
) -> PinnedKeys {
    PinnedKeys::for_contact(EmailPreferences {
        pinned_keys: keys,
        encrypt_to_pinned: encrypt,
        sign,
        scheme,
        ..EmailPreferences::default()
    })
    .with_verification(true, None)
}

#[test]
fn send_preferences_decision_table() {
    let pgp = Pgp::new();
    let proton = new_key(&pgp, "bob@proton.test").public_key();
    let other = new_key(&pgp, "bob@proton.test").public_key();
    let outside = new_key(&pgp, "bob@example.com").public_key();
    let internal = |flags: i32| {
        ApiKeys::new(
            Recipient::Internal,
            vec![ApiKey::new(proton.clone(), flags)],
        )
    };
    let external = ApiKeys::new(Recipient::External, Vec::new());

    let cases = [
        Case {
            name: "internal without a contact",
            api: internal(VALID),
            pinned: PinnedKeys::none(),
            intent: MessageIntent::default(),
            scheme: PackageScheme::Internal,
            mime_type: MimeType::Html,
            encrypt: true,
            key_pinned: false,
            error: None,
        },
        Case {
            name: "internal with the primary key pinned",
            api: internal(VALID),
            pinned: pinned(vec![proton.clone()], None, None, None),
            intent: MessageIntent::default(),
            scheme: PackageScheme::Internal,
            mime_type: MimeType::Html,
            encrypt: true,
            key_pinned: true,
            error: None,
        },
        Case {
            name: "internal with another key pinned",
            api: internal(VALID),
            pinned: pinned(vec![other.clone()], None, None, None),
            intent: MessageIntent::default(),
            scheme: PackageScheme::Internal,
            mime_type: MimeType::Html,
            encrypt: true,
            key_pinned: false,
            error: Some(PreferenceError::PrimaryNotPinned),
        },
        Case {
            name: "internal with a compromised key",
            api: internal(COMPROMISED),
            pinned: PinnedKeys::none(),
            intent: MessageIntent::default(),
            scheme: PackageScheme::Internal,
            mime_type: MimeType::Html,
            encrypt: true,
            key_pinned: false,
            error: Some(PreferenceError::PrimaryCannotSend),
        },
        Case {
            name: "external without keys",
            api: external.clone(),
            pinned: PinnedKeys::none(),
            intent: MessageIntent::default(),
            scheme: PackageScheme::Clear,
            mime_type: MimeType::Html,
            encrypt: false,
            key_pinned: false,
            error: None,
        },
        Case {
            name: "external pinned inline",
            api: external.clone(),
            pinned: pinned(
                vec![outside.clone()],
                Some(true),
                None,
                Some(PgpScheme::Inline),
            ),
            intent: MessageIntent::default(),
            scheme: PackageScheme::PgpInline,
            mime_type: MimeType::PlainText,
            encrypt: true,
            key_pinned: true,
            error: None,
        },
        Case {
            name: "external pinned but only signing",
            api: external.clone(),
            pinned: pinned(vec![outside.clone()], Some(false), Some(true), None),
            intent: MessageIntent::default(),
            scheme: PackageScheme::PgpMime,
            mime_type: MimeType::Multipart,
            encrypt: false,
            key_pinned: false,
            error: None,
        },
        Case {
            name: "external with an unverified contact",
            api: external.clone(),
            pinned: PinnedKeys::for_contact(EmailPreferences::default())
                .with_verification(false, None),
            intent: MessageIntent::default(),
            scheme: PackageScheme::Clear,
            mime_type: MimeType::Html,
            encrypt: false,
            key_pinned: false,
            error: Some(PreferenceError::ContactSignatureNotVerified),
        },
        Case {
            name: "external sent encrypted to outside",
            api: external,
            pinned: PinnedKeys::none(),
            intent: MessageIntent {
                encrypted_outside: true,
                sign: false,
                mime_type: Some(MimeType::PlainText),
            },
            scheme: PackageScheme::EncryptedOutside,
            mime_type: MimeType::PlainText,
            encrypt: true,
            key_pinned: false,
            error: None,
        },
    ];

    for case in cases {
        let preferences = encryption_preferences(
            "bob@proton.test",
            &case.api,
            &case.pinned,
            &MailDefaults::default(),
            None,
            pgp.now(),
        );
        let send = preferences.send_preferences(&case.intent);
        assert_eq!(send.scheme, case.scheme, "{}", case.name);
        assert_eq!(send.mime_type, case.mime_type, "{}", case.name);
        assert_eq!(send.encrypt, case.encrypt, "{}", case.name);
        assert_eq!(send.key_pinned, case.key_pinned, "{}", case.name);
        assert_eq!(send.error, case.error, "{}", case.name);
    }
}

#[test]
fn canonical_emails_follow_schemes() {
    let cases = [
        (
            "Jo.Hn-D_oe+news@Proton.me",
            "johndoe@proton.me",
            "johndoe@proton.me",
        ),
        ("J.Doe+tag@GMail.com", "jdoe@gmail.com", "jdoe@gmail.com"),
        (
            "First.Last+x@Outlook.com",
            "first.last@outlook.com",
            "firstlast@outlook.com",
        ),
        (
            "Mixed.Case+Plus@Example.org",
            "mixed.case+plus@example.org",
            "mixedcase@example.org",
        ),
    ];
    for (email, guessed, internal) in cases {
        assert_eq!(canonical_email_by_guess(email), guessed, "{email}");
        assert_eq!(canonical_internal_email(email), internal, "{email}");
    }
    assert_eq!(
        canonical_email("NoDomain+x", CanonicalScheme::Plus),
        "nodomain"
    );
}

#[test]
fn verification_prefers_pinned_keys() {
    let pgp = Pgp::new();
    let api_key = new_key(&pgp, "bob@proton.test").public_key();
    let pin = new_key(&pgp, "bob@proton.test").public_key();
    let internal = |kt: Option<KtVerification>| {
        ApiKeys::new(
            Recipient::Internal,
            vec![ApiKey::new(api_key.clone(), VALID).primary(true)],
        )
        .with_kt(kt)
    };
    let verified = KtVerification::verified();
    let unverified = KtVerification {
        status: KtStatus::Unverified,
        keys_changed_recently: false,
    };
    let pinned = PinnedKeys::for_contact(EmailPreferences {
        pinned_keys: vec![pin.clone()],
        ..EmailPreferences::default()
    })
    .with_verification(true, None);
    let fingerprints = |keys: &VerificationKeys| {
        keys.keys
            .iter()
            .map(PublicKey::fingerprint)
            .collect::<Vec<_>>()
    };

    let cases = [
        (
            "pinned",
            internal(Some(verified)),
            pinned.clone(),
            KtAvailability::Enabled,
            vec![pin.fingerprint()],
        ),
        (
            "kt verified",
            internal(Some(verified)),
            PinnedKeys::none(),
            KtAvailability::Enabled,
            vec![api_key.fingerprint()],
        ),
        (
            "kt unverified",
            internal(Some(unverified)),
            PinnedKeys::none(),
            KtAvailability::Enabled,
            Vec::new(),
        ),
        (
            "without kt",
            internal(None),
            PinnedKeys::none(),
            KtAvailability::Disabled,
            vec![api_key.fingerprint()],
        ),
        (
            "external",
            ApiKeys::new(
                Recipient::External,
                vec![ApiKey::new(api_key.clone(), VALID)],
            ),
            PinnedKeys::none(),
            KtAvailability::Disabled,
            Vec::new(),
        ),
    ];
    for (name, api, pinned, kt, expected) in cases {
        assert_eq!(
            fingerprints(&VerificationKeys::select(&api, &pinned, kt)),
            expected,
            "{name}"
        );
    }
}
