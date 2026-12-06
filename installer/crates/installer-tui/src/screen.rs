mod storage;

use installer_core::{
    Answers, KEYBOARDS, LOCALES, Offer, Start, Step, Strength, Topic, offered_input_methods,
};

use crate::form::{ButtonId, Choice, Field, FieldId, Form, Tone};

fn index_of<T>(options: &[T], predicate: impl FnMut(&T) -> bool) -> usize {
    options.iter().position(predicate).unwrap_or_default()
}

fn picked<'a, T>(options: &'a [T], form: &Form, id: FieldId) -> Option<&'a T> {
    options.get(form.index(id))
}

#[must_use]
pub(crate) fn build(step: Step, answers: &Answers, timezones: &[String]) -> Form {
    let fields = match step {
        Step::Restore => restore(answers),
        Step::Language => language(answers),
        Step::Keyboard => keyboard(answers),
        Step::Timezone => timezone(answers, timezones),
        Step::Storage => storage::fields(answers),
        Step::Account => account(answers),
        Step::System => system(answers),
        Step::Apps => apps(answers),
        Step::Summary | Step::Install => Vec::new(),
    };
    Form::new(fields, buttons(step))
}

fn buttons(step: Step) -> Vec<ButtonId> {
    match step {
        Step::Restore => vec![ButtonId::Next],
        Step::Summary => vec![ButtonId::Back, ButtonId::Install],
        Step::Install => Vec::new(),
        _ => vec![ButtonId::Back, ButtonId::Next],
    }
}

#[must_use]
pub(crate) fn field_for(topic: Topic) -> Option<FieldId> {
    Some(match topic {
        Topic::BackupPath => FieldId::BackupPath,
        Topic::BackupPassphrase => FieldId::BackupPassphrase,
        Topic::Repository => FieldId::Repository,
        Topic::Timezone => FieldId::Timezone,
        Topic::Disk => FieldId::Disk,
        Topic::Passphrase => FieldId::Passphrase,
        Topic::PassphraseConfirm => FieldId::PassphraseConfirm,
        Topic::Hostname => FieldId::Hostname,
        Topic::Username => FieldId::Username,
        Topic::Password => FieldId::Password,
        Topic::PasswordConfirm => FieldId::PasswordConfirm,
        Topic::RootPassword => FieldId::RootPassword,
        Topic::RootPasswordConfirm => FieldId::RootPasswordConfirm,
        Topic::Unfree => FieldId::AllowUnfree,
        Topic::Restore | Topic::Layout | Topic::Catalog => return None,
    })
}

pub(crate) fn commit(step: Step, form: &Form, answers: &mut Answers, timezones: &[String]) {
    match step {
        Step::Restore => commit_restore(form, answers),
        Step::Language => {
            if let Some(locale) = picked(LOCALES, form, FieldId::Locale) {
                answers.choose_locale(locale);
            }
            answers.english_messages =
                form.on_or(FieldId::EnglishMessages, answers.english_messages);
        }
        Step::Keyboard => {
            if let Some(keyboard) = picked(KEYBOARDS, form, FieldId::Keyboard) {
                answers.keyboard = keyboard;
            }
            for (index, addon) in offered_input_methods().enumerate() {
                answers.choose_input_method(addon, form.is_checked(FieldId::InputMethod(index)));
            }
        }
        Step::Timezone => {
            if let Some(zone) = picked(timezones, form, FieldId::Timezone) {
                answers.timezone.clone_from(zone);
            }
        }
        Step::Storage => storage::commit(form, answers),
        Step::Account => {
            answers.hostname = form.value(FieldId::Hostname).to_owned();
            answers.username = form.value(FieldId::Username).to_owned();
            answers.full_name = form.value(FieldId::FullName).to_owned();
            answers.password = form.secret(FieldId::Password);
            answers.password_confirm = form.secret(FieldId::PasswordConfirm);
            answers.set_root_password = form.is_checked(FieldId::SetRootPassword);
            answers.root_password = form.secret(FieldId::RootPassword);
            answers.root_password_confirm = form.secret(FieldId::RootPasswordConfirm);
        }
        Step::System => {
            answers.allow_unfree = form.is_checked(FieldId::AllowUnfree);
            answers.openssh = form.is_checked(FieldId::OpenSsh);
            answers.ssh_password_auth =
                form.on_or(FieldId::SshPasswordAuth, answers.ssh_password_auth);
            answers.nvidia = form.on_or(FieldId::Nvidia, answers.nvidia);
            answers.sudo_rs = form.is_checked(FieldId::SudoRs);
        }
        Step::Apps => {
            let ids: Vec<String> = answers
                .catalog
                .optional()
                .map(|component| component.id.clone())
                .collect();
            for (index, id) in ids.iter().enumerate() {
                answers.choose_app(id, form.is_checked(FieldId::App(index)));
            }
        }
        Step::Summary | Step::Install => {}
    }
}

#[must_use]
pub(crate) fn detail(step: Step, answers: &Answers) -> Vec<(String, Tone)> {
    match step {
        Step::Restore => restore_detail(answers),
        Step::Storage => storage::detail(answers),

        Step::Account => {
            let password = answers.password.as_str();
            if password.is_empty() {
                return Vec::new();
            }
            let strength = Strength::measure(password);
            let tone = match strength {
                Strength::Weak => Tone::Warning,
                _ => Tone::Plain,
            };
            vec![(format!("Password: {}", strength.label()), tone)]
        }

        Step::System => answers
            .graphics()
            .into_iter()
            .map(|line| (line, Tone::Plain))
            .collect(),

        Step::Apps => {
            let required: Vec<&str> = answers
                .catalog
                .components()
                .iter()
                .filter(|component| component.offer == Offer::Required)
                .map(|component| component.name.as_str())
                .collect();
            match required.is_empty() {
                true => Vec::new(),
                false => vec![(
                    format!("Always installed: {}", required.join(", ")),
                    Tone::Plain,
                )],
            }
        }

        Step::Keyboard => vec![(keyboard_detail(answers), Tone::Plain)],

        Step::Language | Step::Timezone | Step::Summary | Step::Install => Vec::new(),
    }
}

fn restore(answers: &Answers) -> Vec<Field> {
    let mut fields = vec![Field::radio(
        FieldId::Start,
        "Start from",
        Start::ALL
            .iter()
            .map(|start| Choice::new(start.label()))
            .collect(),
        index_of(Start::ALL, |start| *start == answers.start),
    )];
    match answers.start {
        Start::Fresh => {}
        Start::Backup => {
            fields.push(
                Field::text(
                    FieldId::BackupPath,
                    "Backup file",
                    answers.backup_path.clone(),
                )
                .placeholder("/run/media/usb/computer.rikka-backup"),
            );
            fields.push(Field::secret(
                FieldId::BackupPassphrase,
                "Passphrase",
                answers.backup_passphrase.clone(),
            ));
        }
        Start::Repository => fields.push(
            Field::text(
                FieldId::Repository,
                "Repository",
                answers.repository.clone(),
            )
            .placeholder("https://example.com/me/rikka.git"),
        ),
    }
    fields
}

fn commit_restore(form: &Form, answers: &mut Answers) {
    let start = picked(Start::ALL, form, FieldId::Start)
        .copied()
        .unwrap_or_default();
    let backup_path = match form.get(FieldId::BackupPath) {
        Some(_) => form.value(FieldId::BackupPath).to_owned(),
        None => answers.backup_path.clone(),
    };
    let backup_passphrase = match form.get(FieldId::BackupPassphrase) {
        Some(_) => form.secret(FieldId::BackupPassphrase),
        None => answers.backup_passphrase.clone(),
    };
    let repository = match form.get(FieldId::Repository) {
        Some(_) => form.value(FieldId::Repository).to_owned(),
        None => answers.repository.clone(),
    };
    let changed = start != answers.start
        || backup_path != answers.backup_path
        || backup_passphrase.as_str() != answers.backup_passphrase.as_str()
        || repository != answers.repository;
    if changed {
        answers.restored = None;
        answers.restore_problem = None;
    }
    answers.start = start;
    answers.backup_path = backup_path;
    answers.backup_passphrase = backup_passphrase;
    answers.repository = repository;
}

fn restore_detail(answers: &Answers) -> Vec<(String, Tone)> {
    let Some(restored) = &answers.restored else {
        return match answers.start {
            Start::Fresh => Vec::new(),
            Start::Backup | Start::Repository => vec![(
                "Next reads it; the answers that follow start from what it holds.".to_owned(),
                Tone::Plain,
            )],
        };
    };
    let mut lines = vec![(
        format!("Restores {} configuration modules.", restored.modules.len()),
        Tone::Plain,
    )];
    if restored.pending.is_some() {
        lines.push((
            format!(
                "{} changed settings and {} sign-ins finish in Settings → Backup & restore after the first login.",
                restored.preferences, restored.sign_ins
            ),
            Tone::Plain,
        ));
    }
    lines
}

fn language(answers: &Answers) -> Vec<Field> {
    let selected = index_of(LOCALES, |locale| locale == answers.locale);
    let options = LOCALES
        .iter()
        .map(|locale| Choice::with_note(locale.label, locale.name))
        .collect();

    let mut fields = vec![Field::dropdown(
        FieldId::Locale,
        "Locale",
        options,
        selected,
    )];
    if !answers.locale.english {
        fields.push(Field::checkbox(
            FieldId::EnglishMessages,
            "English messages",
            answers.english_messages,
        ));
    }
    fields
}

fn keyboard(answers: &Answers) -> Vec<Field> {
    let selected = index_of(KEYBOARDS, |keyboard| keyboard == answers.keyboard);
    let options = KEYBOARDS
        .iter()
        .map(|keyboard| {
            let note = match keyboard.variant {
                "" => keyboard.layout.to_owned(),
                variant => format!("{}({variant})", keyboard.layout),
            };
            Choice::with_note(keyboard.label, note)
        })
        .collect();

    let mut fields = vec![Field::dropdown(
        FieldId::Keyboard,
        "Keyboard",
        options,
        selected,
    )];
    let chosen: Vec<&str> = answers.input_methods().map(|addon| addon.package).collect();
    fields.extend(offered_input_methods().enumerate().map(|(index, addon)| {
        Field::checkbox(
            FieldId::InputMethod(index),
            addon.title,
            chosen.contains(&addon.package),
        )
    }));
    fields
}

fn keyboard_detail(answers: &Answers) -> String {
    match answers.keyboard.is_latin() {
        true => "Also used to unlock the disk at boot and in the text console.".to_owned(),
        false => format!(
            "Disk unlock and the text console use English (US); the desktop types {} too.",
            answers.keyboard.label
        ),
    }
}

fn timezone(answers: &Answers, timezones: &[String]) -> Vec<Field> {
    let selected = index_of(timezones, |zone| *zone == answers.timezone);
    let options = timezones
        .iter()
        .map(|zone| Choice::new(zone.as_str()))
        .collect();

    vec![Field::dropdown(
        FieldId::Timezone,
        "Time zone",
        options,
        selected,
    )]
}

fn account(answers: &Answers) -> Vec<Field> {
    let mut fields = vec![
        Field::text(FieldId::Hostname, "Hostname", answers.hostname.clone()),
        Field::text(FieldId::Username, "Username", answers.username.clone()).placeholder("user"),
        Field::text(FieldId::FullName, "Full name", answers.full_name.clone())
            .placeholder("optional"),
        Field::secret(FieldId::Password, "Password", answers.password.clone()),
        Field::secret(
            FieldId::PasswordConfirm,
            "Confirm",
            answers.password_confirm.clone(),
        ),
        Field::checkbox(
            FieldId::SetRootPassword,
            "Set a root password",
            answers.set_root_password,
        ),
    ];

    if answers.set_root_password {
        fields.push(Field::secret(
            FieldId::RootPassword,
            "Root password",
            answers.root_password.clone(),
        ));
        fields.push(Field::secret(
            FieldId::RootPasswordConfirm,
            "Confirm",
            answers.root_password_confirm.clone(),
        ));
    }

    fields
}

fn system(answers: &Answers) -> Vec<Field> {
    let mut fields = vec![Field::checkbox(
        FieldId::OpenSsh,
        "OpenSSH server",
        answers.openssh,
    )];

    if answers.openssh {
        fields.push(Field::checkbox(
            FieldId::SshPasswordAuth,
            "SSH password authentication",
            answers.ssh_password_auth,
        ));
    }

    if answers.nvidia_offer().is_some() {
        fields.push(Field::checkbox(
            FieldId::Nvidia,
            "NVIDIA driver",
            answers.nvidia,
        ));
    }
    fields.push(Field::checkbox(
        FieldId::AllowUnfree,
        "Allow unfree packages",
        answers.allow_unfree,
    ));
    fields.push(Field::checkbox(
        FieldId::SudoRs,
        "Use sudo-rs",
        answers.sudo_rs,
    ));
    fields
}

fn apps(answers: &Answers) -> Vec<Field> {
    answers
        .catalog
        .optional()
        .enumerate()
        .map(|(index, component)| {
            Field::checkbox(
                FieldId::App(index),
                format!("{} — {}", component.name, component.summary),
                answers.apps.contains(&component.id),
            )
        })
        .collect()
}
