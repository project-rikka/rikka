use installer_core::{
    Answers, Issue, Method, NameIssue, Secret, Start, Step, Topic, suggest_username, validate_step,
};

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
fn restore_step_appears_only_when_restoring() {
    let fresh = answers();
    assert!(!Step::path(&fresh).contains(&Step::Restore));
    assert_eq!(Step::Welcome.next(&fresh), Some(Step::Network));
    assert_eq!(Step::Network.previous(&fresh), Some(Step::Welcome));

    let restoring = Answers {
        start: Start::Backup,
        ..answers()
    };
    assert_eq!(Step::Welcome.next(&restoring), Some(Step::Restore));
    assert_eq!(Step::Network.previous(&restoring), Some(Step::Restore));
}

#[test]
fn network_step_waits_for_a_connection() {
    let offline = Answers {
        online: false,
        ..answers()
    };
    let issues: Vec<Issue> = validate_step(&offline, Step::Network)
        .into_iter()
        .map(|problem| problem.issue)
        .collect();
    assert_eq!(issues, [Issue::Offline]);
    assert!(validate_step(&answers(), Step::Network).is_empty());
}

#[test]
fn suggests_a_username_from_the_full_name() {
    for (full_name, suggested) in [
        ("Eldo Debug", "eldo"),
        ("  Rikka  ", "rikka"),
        ("2nd Person", "_2nd"),
        ("六花", ""),
    ] {
        assert_eq!(suggest_username(full_name), suggested, "{full_name}");
    }

    let mut naming = answers();
    naming.username.clear();
    naming.name("Eldo Debug");
    assert_eq!(naming.username, "eldo");
    naming.name("Rikka Takanashi");
    assert_eq!(naming.username, "rikka");
    naming.username = "chosen".to_owned();
    naming.name("Someone Else");
    assert_eq!(naming.username, "chosen");
}

#[test]
fn reserved_usernames_are_named() {
    let issues: Vec<Issue> = validate_step(&account("nixos", "root"), Step::Account)
        .into_iter()
        .map(|problem| problem.issue)
        .collect();
    assert_eq!(
        issues,
        [Issue::Username(NameIssue::Reserved("root".to_owned()))]
    );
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

#[test]
fn storage_problems_name_their_field() {
    let topics = |answers: &Answers| -> Vec<Topic> {
        validate_step(answers, Step::Storage)
            .into_iter()
            .map(|problem| problem.topic)
            .collect()
    };

    let mut mismatched = answers();
    mismatched.storage.encrypt = true;
    mismatched.storage.passphrase = Secret::from("one passphrase");
    mismatched.storage.passphrase_confirm = Secret::from("another one");
    assert_eq!(topics(&mismatched), [Topic::PassphraseConfirm]);

    let mut untouched = answers();
    untouched.storage.method = Method::Manual;
    let found = topics(&untouched);
    assert!(!found.is_empty());
    assert!(
        found.iter().all(|topic| *topic == Topic::Layout),
        "{found:?}"
    );

    let mut nothing = answers();
    nothing.storage.target = None;
    assert_eq!(topics(&nothing), [Topic::Disk]);
}
