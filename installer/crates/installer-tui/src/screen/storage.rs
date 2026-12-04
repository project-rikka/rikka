use installer_core::{Answers, Disk, Filesystem, Method, Storage};

use crate::{
    editor,
    form::{Choice, Field, FieldId, Form, Tone},
};

pub(super) fn fields(answers: &Answers) -> Vec<Field> {
    let storage = &answers.storage;
    let mut fields = vec![Field::radio(
        FieldId::Method,
        "Use",
        Method::ALL
            .iter()
            .map(|method| Choice::new(method.label()))
            .collect(),
        Method::ALL
            .iter()
            .position(|method| *method == storage.method)
            .unwrap_or_default(),
    )];

    match storage.method {
        Method::Erase => {
            let target = storage
                .disks()
                .position(|disk| Some(&disk.path) == storage.target.as_ref())
                .unwrap_or_default();
            fields.push(Field::list(
                FieldId::Disk,
                "Disk",
                storage.disks().map(disk_choice).collect(),
                target,
            ));
            fields.push(Field::radio(
                FieldId::Filesystem,
                "Filesystem",
                Filesystem::ROOT
                    .iter()
                    .map(|filesystem| Choice::new(filesystem.label()))
                    .collect(),
                Filesystem::ROOT
                    .iter()
                    .position(|filesystem| *filesystem == storage.filesystem)
                    .unwrap_or_default(),
            ));
            fields.push(Field::checkbox(
                FieldId::Encrypt,
                "Encrypt with LUKS2",
                storage.encrypt,
            ));
        }
        Method::Manual => fields.push(Field::editor(
            FieldId::Partitions,
            editor::rows(&storage.manual).len(),
            0,
        )),
    }

    if storage.encrypts() {
        fields.push(Field::secret(
            FieldId::Passphrase,
            "Passphrase",
            storage.passphrase.clone(),
        ));
        fields.push(Field::secret(
            FieldId::PassphraseConfirm,
            "Confirm",
            storage.passphrase_confirm.clone(),
        ));
    }
    fields.push(Field::checkbox(
        FieldId::Zram,
        format!(
            "Swap in compressed memory (zram, up to {}% of RAM)",
            Storage::ZRAM_PERCENT
        ),
        storage.zram,
    ));
    fields
}

fn disk_choice(disk: &Disk) -> Choice {
    Choice::with_note(
        format!(
            "{:<10} {:>8}  {}",
            disk.name,
            disk.size.to_string(),
            disk.model_or_kind()
        ),
        disk.facts(disk.table.label()).join(", "),
    )
}

pub(super) fn commit(form: &Form, answers: &mut Answers) {
    let storage = &mut answers.storage;
    if let Some(method) = Method::ALL.get(form.index(FieldId::Method)) {
        storage.method = *method;
    }
    if form.get(FieldId::Disk).is_some() {
        let target = storage
            .disks()
            .nth(form.index(FieldId::Disk))
            .map(|disk| disk.path.clone());
        storage.target = target;
    }
    if form.get(FieldId::Filesystem).is_some()
        && let Some(filesystem) = Filesystem::ROOT.get(form.index(FieldId::Filesystem))
    {
        storage.filesystem = *filesystem;
    }
    storage.encrypt = form.on_or(FieldId::Encrypt, storage.encrypt);
    if form.get(FieldId::Passphrase).is_some() {
        storage.passphrase = form.secret(FieldId::Passphrase);
        storage.passphrase_confirm = form.secret(FieldId::PassphraseConfirm);
    }
    storage.zram = form.on_or(FieldId::Zram, storage.zram);
}

pub(super) fn detail(answers: &Answers) -> Vec<(String, Tone)> {
    let storage = &answers.storage;
    match storage.method {
        Method::Erase => storage
            .target()
            .filter(|_| storage.layout().is_ok())
            .map(|disk| {
                vec![(
                    format!("Everything on {} ({}) is erased.", disk.name, disk.size),
                    Tone::Danger,
                )]
            })
            .unwrap_or_default(),
        Method::Manual => {
            let destroyed = storage
                .manual
                .changes()
                .iter()
                .filter(|change| change.destroys())
                .count();
            match destroyed {
                0 => Vec::new(),
                count => vec![(
                    format!(
                        "{count} planned change(s) erase data; nothing is written before Install."
                    ),
                    Tone::Warning,
                )],
            }
        }
    }
}
