use crate::{
    answers::Answers, distribution::RIKKA_FLAKE, restore::Start, step::Step, storage::Method,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub step: Step,
    pub topic: Topic,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    BackupPath,
    BackupPassphrase,
    Repository,
    Restore,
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
    let mut problems: Vec<Problem> = Step::ALL
        .iter()
        .take_while(|step| **step != Step::Summary)
        .flat_map(|step| validate_step(answers, *step))
        .collect();
    if answers.start != Start::Fresh && answers.restored.is_none() {
        problems.push(Problem {
            step: Step::Restore,
            topic: Topic::Restore,
            message: "Read the backup on the Start step first.".to_owned(),
        });
    }
    problems
}

#[must_use]
pub fn validate_step(answers: &Answers, step: Step) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut fail = |topic: Topic, message: String| {
        problems.push(Problem {
            step,
            topic,
            message,
        });
    };

    match step {
        Step::Restore => {
            match answers.start {
                Start::Fresh => {}
                Start::Backup => {
                    if answers.backup_path.trim().is_empty() {
                        fail(
                            Topic::BackupPath,
                            "Enter the path of the backup file.".to_owned(),
                        );
                    }
                    if answers.backup_passphrase.as_str().is_empty() {
                        fail(
                            Topic::BackupPassphrase,
                            "Enter the backup's passphrase.".to_owned(),
                        );
                    }
                }
                Start::Repository => {
                    if answers.repository.trim().is_empty() {
                        fail(
                            Topic::Repository,
                            "Enter the repository to clone.".to_owned(),
                        );
                    }
                }
            }
            if let Some(problem) = &answers.restore_problem {
                fail(Topic::Restore, problem.clone());
            }
        }

        Step::Language | Step::Keyboard => {}

        Step::Timezone => {
            if answers.timezone.trim().is_empty() {
                fail(Topic::Timezone, "Choose a time zone.".to_owned());
            }
        }

        Step::Storage => {
            let storage = &answers.storage;
            match (storage.method, storage.layout()) {
                (_, Ok(layout)) => {
                    for flaw in layout.problems() {
                        fail(Topic::Layout, flaw.to_string());
                    }
                }
                (Method::Erase, Err(error)) => fail(Topic::Disk, error.to_string()),
                (Method::Manual, Err(error)) => fail(Topic::Layout, error.to_string()),
            }
            if storage.encrypts() {
                check_secret(
                    storage.passphrase.as_str(),
                    storage.passphrase_confirm.as_str(),
                    "Passphrase",
                    [Topic::Passphrase, Topic::PassphraseConfirm],
                    &mut fail,
                );
            }
        }

        Step::Account => {
            if let Err(message) = check_hostname(&answers.hostname) {
                fail(Topic::Hostname, message);
            }
            if let Err(message) = check_username(&answers.username) {
                fail(Topic::Username, message);
            }
            check_secret(
                answers.password.as_str(),
                answers.password_confirm.as_str(),
                "Password",
                [Topic::Password, Topic::PasswordConfirm],
                &mut fail,
            );
            if answers.set_root_password {
                check_secret(
                    answers.root_password.as_str(),
                    answers.root_password_confirm.as_str(),
                    "Root password",
                    [Topic::RootPassword, Topic::RootPasswordConfirm],
                    &mut fail,
                );
            }
        }

        Step::System => {
            if answers.nvidia_driver().is_some() && !answers.allow_unfree {
                fail(
                    Topic::Unfree,
                    "NVIDIA's driver is unfree. Turn on \"Allow unfree packages\".".to_owned(),
                );
            }
        }

        Step::Apps => {
            if answers.catalog.is_empty() {
                fail(
                    Topic::Catalog,
                    format!(
                        "The Rikka catalog could not be read from {RIKKA_FLAKE}. Check the \
                         network and start the installer again."
                    ),
                );
            }
        }

        Step::Summary | Step::Install => problems.extend(validate(answers)),
    }

    problems
}

fn check_secret(
    value: &str,
    confirm: &str,
    what: &str,
    [entry, confirmation]: [Topic; 2],
    fail: &mut impl FnMut(Topic, String),
) {
    if value.is_empty() {
        fail(entry, format!("{what} is empty."));
    } else if value != confirm {
        fail(confirmation, format!("{what} does not match."));
    }
}

fn check_hostname(hostname: &str) -> Result<(), String> {
    if hostname.is_empty() {
        return Err("Hostname is empty.".to_owned());
    }
    if hostname.len() > 63 {
        return Err("Hostname is longer than 63 characters.".to_owned());
    }
    if hostname.contains('.') {
        return Err("Hostname cannot contain a dot.".to_owned());
    }
    if !hostname
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return Err("Hostname takes letters, digits and hyphens only.".to_owned());
    }
    if hostname.starts_with('-') || hostname.ends_with('-') {
        return Err("Hostname cannot start or end with a hyphen.".to_owned());
    }
    Ok(())
}

fn check_username(username: &str) -> Result<(), String> {
    if username.is_empty() {
        return Err("Username is empty.".to_owned());
    }
    if username.len() > 32 {
        return Err("Username is longer than 32 characters.".to_owned());
    }
    let mut chars = username.chars();
    let first = chars.next().unwrap_or_default();
    if !(first.is_ascii_lowercase() || first == '_') {
        return Err("Username must start with a lowercase letter or an underscore.".to_owned());
    }
    if !chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-') {
        return Err(
            "Username takes lowercase letters, digits, underscores and hyphens only.".to_owned(),
        );
    }
    if RESERVED_USERNAMES.contains(&username) {
        return Err(format!("{username} is a name the system uses."));
    }
    Ok(())
}
