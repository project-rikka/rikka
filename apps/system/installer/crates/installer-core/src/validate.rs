use crate::{
    answers::Answers,
    layout::{Flaw, LayoutError},
    restore::Start,
    step::Step,
    storage::Method,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub step: Step,
    pub topic: Topic,
    pub issue: Issue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    BackupPath,
    BackupPassphrase,
    Repository,
    Restore,
    Network,
    Timezone,
    Disk,
    Layout,
    Passphrase,
    PassphraseConfirm,
    Hostname,
    Username,
    Password,
    PasswordConfirm,
    RootPassword,
    RootPasswordConfirm,
    Unfree,
    Catalog,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    NoBackupPath,
    NoBackupPassphrase,
    NoRepository,
    RestoreFailed(String),
    RestoreUnread,
    Offline,
    NoTimezone,
    Layout(LayoutError),
    Flaw(Flaw),
    EmptySecret(SecretKind),
    UnmatchedSecret(SecretKind),
    Hostname(NameIssue),
    Username(NameIssue),
    UnfreeDriver,
    NoCatalog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretKind {
    Passphrase,
    Password,
    RootPassword,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameIssue {
    Empty,
    TooLong { limit: usize },
    Dot,
    Characters,
    EdgeHyphen,
    FirstCharacter,
    Reserved(String),
}

pub const HOSTNAME_LIMIT: usize = 63;

pub const USERNAME_LIMIT: usize = 32;

const RESERVED_USERNAMES: &[&str] = &[
    "root",
    "nobody",
    "daemon",
    "bin",
    "sys",
    "sync",
    "nixbld",
    "nscd",
    "systemd-network",
    "systemd-resolve",
    "messagebus",
    "sshd",
    "nixos",
];

#[must_use]
pub fn validate(answers: &Answers) -> Vec<Problem> {
    let mut problems: Vec<Problem> = Step::path(answers)
        .into_iter()
        .take_while(|step| *step != Step::Summary)
        .flat_map(|step| validate_step(answers, step))
        .collect();
    if answers.start != Start::Fresh && answers.restored.is_none() {
        problems.push(Problem {
            step: Step::Restore,
            topic: Topic::Restore,
            issue: Issue::RestoreUnread,
        });
    }
    problems
}

#[must_use]
pub fn validate_step(answers: &Answers, step: Step) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut fail = |topic: Topic, issue: Issue| {
        problems.push(Problem { step, topic, issue });
    };

    match step {
        Step::Welcome => {}

        Step::Restore => {
            match answers.start {
                Start::Fresh => {}
                Start::Backup => {
                    if answers.backup_path.trim().is_empty() {
                        fail(Topic::BackupPath, Issue::NoBackupPath);
                    }
                    if answers.backup_passphrase.as_str().is_empty() {
                        fail(Topic::BackupPassphrase, Issue::NoBackupPassphrase);
                    }
                }
                Start::Repository => {
                    if answers.repository.trim().is_empty() {
                        fail(Topic::Repository, Issue::NoRepository);
                    }
                }
            }
            if let Some(problem) = &answers.restore_problem {
                fail(Topic::Restore, Issue::RestoreFailed(problem.clone()));
            }
        }

        Step::Network => {
            if !answers.online {
                fail(Topic::Network, Issue::Offline);
            }
        }

        Step::Region => {
            if answers.timezone.trim().is_empty() {
                fail(Topic::Timezone, Issue::NoTimezone);
            }
        }

        Step::Storage => {
            let storage = &answers.storage;
            match (storage.method, storage.layout()) {
                (_, Ok(layout)) => {
                    for flaw in layout.problems() {
                        fail(Topic::Layout, Issue::Flaw(flaw));
                    }
                }
                (Method::Erase | Method::Alongside, Err(error)) => {
                    fail(Topic::Disk, Issue::Layout(error));
                }
                (Method::Manual, Err(error)) => fail(Topic::Layout, Issue::Layout(error)),
            }
            if storage.encrypts() {
                check_secret(
                    storage.passphrase.as_str(),
                    storage.passphrase_confirm.as_str(),
                    SecretKind::Passphrase,
                    [Topic::Passphrase, Topic::PassphraseConfirm],
                    &mut fail,
                );
            }
        }

        Step::Account => {
            if let Err(issue) = check_hostname(&answers.hostname) {
                fail(Topic::Hostname, Issue::Hostname(issue));
            }
            if let Err(issue) = check_username(&answers.username) {
                fail(Topic::Username, Issue::Username(issue));
            }
            check_secret(
                answers.password.as_str(),
                answers.password_confirm.as_str(),
                SecretKind::Password,
                [Topic::Password, Topic::PasswordConfirm],
                &mut fail,
            );
            if answers.set_root_password {
                check_secret(
                    answers.root_password.as_str(),
                    answers.root_password_confirm.as_str(),
                    SecretKind::RootPassword,
                    [Topic::RootPassword, Topic::RootPasswordConfirm],
                    &mut fail,
                );
            }
        }

        Step::Apps => {
            if answers.catalog.is_empty() {
                fail(Topic::Catalog, Issue::NoCatalog);
            }
        }

        Step::System => {
            if answers.nvidia_driver().is_some() && !answers.allow_unfree {
                fail(Topic::Unfree, Issue::UnfreeDriver);
            }
        }

        Step::Summary | Step::Install => problems.extend(validate(answers)),
    }

    problems
}

fn check_secret(
    value: &str,
    confirm: &str,
    kind: SecretKind,
    [entry, confirmation]: [Topic; 2],
    fail: &mut impl FnMut(Topic, Issue),
) {
    if value.is_empty() {
        fail(entry, Issue::EmptySecret(kind));
    } else if value != confirm {
        fail(confirmation, Issue::UnmatchedSecret(kind));
    }
}

fn check_hostname(hostname: &str) -> Result<(), NameIssue> {
    if hostname.is_empty() {
        return Err(NameIssue::Empty);
    }
    if hostname.len() > HOSTNAME_LIMIT {
        return Err(NameIssue::TooLong {
            limit: HOSTNAME_LIMIT,
        });
    }
    if hostname.contains('.') {
        return Err(NameIssue::Dot);
    }
    if !hostname
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return Err(NameIssue::Characters);
    }
    if hostname.starts_with('-') || hostname.ends_with('-') {
        return Err(NameIssue::EdgeHyphen);
    }
    Ok(())
}

fn check_username(username: &str) -> Result<(), NameIssue> {
    if username.is_empty() {
        return Err(NameIssue::Empty);
    }
    if username.len() > USERNAME_LIMIT {
        return Err(NameIssue::TooLong {
            limit: USERNAME_LIMIT,
        });
    }
    let mut chars = username.chars();
    let first = chars.next().unwrap_or_default();
    if !(first.is_ascii_lowercase() || first == '_') {
        return Err(NameIssue::FirstCharacter);
    }
    if !chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-') {
        return Err(NameIssue::Characters);
    }
    if RESERVED_USERNAMES.contains(&username) {
        return Err(NameIssue::Reserved(username.to_owned()));
    }
    Ok(())
}

#[must_use]
pub fn suggest_username(full_name: &str) -> String {
    let mut suggestion: String = full_name
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .flat_map(|ch| ch.to_lowercase())
        .collect();
    if suggestion.starts_with(|ch: char| ch.is_ascii_digit()) {
        suggestion.insert(0, '_');
    }
    suggestion.truncate(USERNAME_LIMIT);
    suggestion
}
