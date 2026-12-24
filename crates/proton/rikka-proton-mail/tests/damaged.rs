use rikka_proton_mail::{MimeMessage, SieveScript};
use rikka_test_property::Property;

use crate::mime::{ALTERNATIVE, LEGACY, PROTECTED, RELATED};

const SIEVE: &str = r#"require ["fileinto", "imap4flags", "vnd.proton.expire"];
# comment
if allof (address :contains ["from", "to"] ["ana@example.test"], not size :over 10K) {
    fileinto "Wichtig";
    addflag "\\Seen";
    expire "day" "3";
} elsif header :matches "subject" text:
multi
line
.
{ discard; } else { keep; }
"#;

#[test]
fn damaged_messages_never_panic() {
    Property::new().cases(2048).check(
        |source| {
            let original = source.pick(&[ALTERNATIVE, RELATED, PROTECTED, LEGACY]);
            source.damage(original.as_bytes()).0
        },
        |damaged| {
            let _ = MimeMessage::parse(&damaged);
        },
    );
}

#[test]
fn damaged_scripts_never_panic() {
    Property::new().cases(2048).check(
        |source| source.damage(SIEVE.as_bytes()).into_text(),
        |damaged| {
            let _ = SieveScript::parse(&damaged);
        },
    );
}
