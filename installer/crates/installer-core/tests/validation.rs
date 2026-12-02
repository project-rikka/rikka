use installer_core::{Answers, Secret, Step, validate_step};

use crate::support::answers;

fn account(hostname: &str, username: &str) -> Answers {
    Answers {
        hostname: hostname.to_owned(),
        username: username.to_owned(),
        password_confirm: Secret::from("correct horse battery"),
        ..answers()
    }
}

#[test]
fn validates_hostnames_and_usernames() {
    for (hostname, username, accepted) in [
        ("nixos", "eldodebug", true),
        ("rikka-01", "_service", true),
        ("", "eldodebug", false),
        ("-nixos", "eldodebug", false),
        ("nixos.local", "eldodebug", false),
        ("ホスト", "eldodebug", false),
        ("nixos", "1st", false),
        ("nixos", "Eldo", false),
        ("nixos", "root", false),
    ] {
        assert_eq!(
            validate_step(&account(hostname, username), Step::Account).is_empty(),
            accepted,
            "{hostname} {username}"
        );
    }
}

#[test]
fn account_takes_any_matching_password() {
    for (password, confirm, accepted) in [
        ("a", "a", true),
        ("1234", "1234", true),
        ("correct horse battery", "correct horse batter", false),
        ("", "", false),
    ] {
        let answers = Answers {
            password: Secret::from(password),
            password_confirm: Secret::from(confirm),
            ..answers()
        };
        assert_eq!(
            validate_step(&answers, Step::Account).is_empty(),
            accepted,
            "{password:?} {confirm:?}"
        );
    }
}
