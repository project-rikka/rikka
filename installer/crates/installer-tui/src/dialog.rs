use crossterm::event::KeyEvent;
use installer_core::{
    Amount, ByteSize, Content, Extent, Filesystem, Flaw, Format, Layout, LayoutError, Partition,
    Planned, Subvolume, is_mount_point, is_mountable, is_subvolume_name,
};

use crate::form::{Action, ButtonId, Choice, Field, FieldId, Form};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    New { disk: usize, free: Extent },
    Existing { disk: usize, number: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Keep,
    Format(Filesystem),
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Format(filesystem) => filesystem.label(),
        }
    }

    fn mounts(self) -> bool {
        match self {
            Self::Keep => true,
            Self::Format(filesystem) => filesystem.mounts(),
        }
    }

    fn encrypts(self) -> bool {
        matches!(self, Self::Format(filesystem) if filesystem.encrypts())
    }

    fn is_btrfs(self) -> bool {
        self == Self::Format(Filesystem::Btrfs)
    }
}

#[derive(Clone, Debug)]
struct Draft {
    size: String,
    kind: Kind,
    mount: String,
    encrypt: bool,
    compress: bool,
    subvolumes: Option<Vec<(String, String)>>,
}

impl Draft {
    fn fresh() -> Self {
        Self {
            size: String::new(),
            kind: Kind::Format(Filesystem::Btrfs),
            mount: String::new(),
            encrypt: false,
            compress: true,
            subvolumes: None,
        }
    }

    fn of(content: &Content) -> Self {
        match content {
            Content::Keep { mount } => Self {
                kind: Kind::Keep,
                mount: mount.clone().unwrap_or_default(),
                ..Self::fresh()
            },
            Content::Format(format) => Self {
                size: String::new(),
                kind: Kind::Format(format.filesystem),
                mount: format.mount.clone().unwrap_or_default(),
                encrypt: format.encrypt,
                compress: format.compress || format.filesystem != Filesystem::Btrfs,
                subvolumes: (!format.subvolumes.is_empty()).then(|| {
                    format
                        .subvolumes
                        .iter()
                        .map(|subvolume| (subvolume.name.clone(), subvolume.mount.clone()))
                        .collect()
                }),
            },
        }
    }

    fn uses_subvolumes(&self) -> bool {
        self.kind.is_btrfs() && self.subvolumes.is_some()
    }

    fn mount(&self) -> Option<String> {
        let mount = self.mount.trim();
        (self.kind.mounts() && !self.uses_subvolumes() && !mount.is_empty())
            .then(|| mount.to_owned())
    }

    fn rows(&self) -> &[(String, String)] {
        self.subvolumes.as_deref().unwrap_or_default()
    }

    fn content(&self) -> Content {
        match self.kind {
            Kind::Keep => Content::Keep {
                mount: self.mount(),
            },
            Kind::Format(filesystem) => Content::Format(Format {
                filesystem,
                encrypt: self.encrypt && filesystem.encrypts(),
                mount: self.mount(),
                compress: filesystem == Filesystem::Btrfs && self.compress,
                subvolumes: match self.uses_subvolumes() {
                    true => self
                        .rows()
                        .iter()
                        .filter(|(name, _)| !name.trim().is_empty())
                        .map(|(name, mount)| Subvolume::new(name.trim(), mount.trim()))
                        .collect(),
                    false => Vec::new(),
                },
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Stay,
    Close,
    Apply,
}

#[derive(Debug)]
pub(crate) struct PartitionDialog {
    target: Target,
    title: String,
    facts: String,
    kinds: Vec<Kind>,
    kept: Option<Partition>,
    draft: Draft,
    form: Form,
    attempted: bool,
    refusal: Option<String>,
}

impl PartitionDialog {
    #[must_use]
    pub(crate) fn create(layout: &Layout, disk: usize, free: Extent) -> Self {
        let name = &layout.disks()[disk].disk().name;
        Self::new(
            Target::New { disk, free },
            "New partition".to_owned(),
            format!("{} free on {name}", free.length()),
            None,
            Draft::fresh(),
        )
    }

    #[must_use]
    pub(crate) fn edit(layout: &Layout, disk: usize, number: u32) -> Option<Self> {
        let partition = layout.disks().get(disk)?.partition(number)?;
        Some(Self::new(
            Target::Existing { disk, number },
            format!("Edit {}", partition.node),
            facts(partition),
            partition.was.clone(),
            Draft::of(&partition.content),
        ))
    }

    fn new(
        target: Target,
        title: String,
        facts: String,
        kept: Option<Partition>,
        draft: Draft,
    ) -> Self {
        let kinds = kept
            .is_some()
            .then_some(Kind::Keep)
            .into_iter()
            .chain(
                Filesystem::ALL
                    .iter()
                    .map(|filesystem| Kind::Format(*filesystem)),
            )
            .collect();
        let mut dialog = Self {
            target,
            title,
            facts,
            kinds,
            kept,
            draft,
            form: Form::new(Vec::new(), Vec::new()),
            attempted: false,
            refusal: None,
        };
        dialog.form = dialog.build();
        dialog
    }

    #[must_use]
    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    #[must_use]
    pub(crate) fn facts(&self) -> &str {
        &self.facts
    }

    #[must_use]
    pub(crate) fn form(&self) -> &Form {
        &self.form
    }

    #[must_use]
    pub(crate) fn refusal(&self) -> Option<&str> {
        self.refusal.as_deref()
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Outcome {
        match self.form.key(key) {
            Action::Edited => {
                self.refusal = None;
                self.refresh();
                Outcome::Stay
            }
            Action::Default | Action::Press(ButtonId::Apply) => Outcome::Apply,
            Action::Cancel | Action::Press(ButtonId::Cancel) => Outcome::Close,
            _ => Outcome::Stay,
        }
    }

    pub(crate) fn apply(&mut self, layout: &mut Layout) -> bool {
        self.refresh();
        let errors = self.errors_now();
        if let Some((field, _)) = errors.first() {
            self.attempted = true;
            self.form.focus_field(*field);
            return false;
        }
        let outcome = match (self.target, self.draft.content()) {
            (Target::New { disk, free }, Content::Format(format)) => {
                let size = self.size(free).and_then(|size| {
                    layout
                        .create(disk, free, size, format)
                        .map_err(|error| error.to_string())
                });
                size.map(|_| ())
            }
            (Target::New { .. }, Content::Keep { .. }) => {
                Err(LayoutError::NothingToKeep.to_string())
            }
            (Target::Existing { disk, number }, content) => layout
                .change(disk, number, content)
                .map_err(|error| error.to_string()),
        };
        match outcome {
            Ok(()) => true,
            Err(refusal) => {
                self.refusal = Some(refusal);
                false
            }
        }
    }

    #[must_use]
    pub(crate) fn errors(&self) -> Vec<(FieldId, String)> {
        match self.attempted {
            true => self.errors_now(),
            false => Vec::new(),
        }
    }

    fn errors_now(&self) -> Vec<(FieldId, String)> {
        let mut errors = Vec::new();
        if let Target::New { free, .. } = self.target
            && let Err(message) = self.size(free)
        {
            errors.push((FieldId::Size, message));
        }
        if let Some(mount) = self.draft.mount() {
            if !is_mount_point(&mount) {
                errors.push((FieldId::MountPoint, Flaw::BadMount(mount).to_string()));
            } else if self.draft.kind == Kind::Keep
                && let Some(kept) = &self.kept
            {
                let fstype = kept.filesystem.as_deref().unwrap_or("nothing");
                if !is_mountable(fstype) {
                    let flaw = Flaw::CannotMount {
                        node: kept.node.clone(),
                        fstype: fstype.to_owned(),
                    };
                    errors.push((FieldId::MountPoint, flaw.to_string()));
                }
            }
        }
        if self.draft.uses_subvolumes() {
            for (index, (name, mount)) in self.draft.rows().iter().enumerate() {
                let (name, mount) = (name.trim(), mount.trim());
                if name.is_empty() && !mount.is_empty() {
                    errors.push((
                        FieldId::SubvolumeName(index),
                        "Name this subvolume.".to_owned(),
                    ));
                } else if !name.is_empty() && !is_subvolume_name(name) {
                    errors.push((
                        FieldId::SubvolumeName(index),
                        Flaw::BadSubvolume(name.to_owned()).to_string(),
                    ));
                }
                if !mount.is_empty() && !is_mount_point(mount) {
                    errors.push((
                        FieldId::SubvolumeMount(index),
                        Flaw::BadMount(mount.to_owned()).to_string(),
                    ));
                }
            }
        }
        errors
    }

    fn size(&self, free: Extent) -> Result<ByteSize, String> {
        self.draft
            .size
            .parse::<Amount>()
            .and_then(|amount| amount.resolve(free.length()))
            .map_err(|error| error.to_string())
    }

    fn refresh(&mut self) {
        self.commit();
        let rebuilt = self.build();
        if rebuilt.shape() != self.form.shape() {
            let mut rebuilt = rebuilt;
            rebuilt.carry_from(&self.form);
            self.form = rebuilt;
        }
    }

    fn commit(&mut self) {
        let form = &self.form;
        let draft = &mut self.draft;
        if form.get(FieldId::Size).is_some() {
            draft.size = form.value(FieldId::Size).to_owned();
        }
        if let Some(kind) = self.kinds.get(form.index(FieldId::Content)) {
            draft.kind = *kind;
        }
        if form.get(FieldId::MountPoint).is_some() {
            draft.mount = form.value(FieldId::MountPoint).to_owned();
        }
        draft.encrypt = form.on_or(FieldId::Encrypted, draft.encrypt);
        draft.compress = form.on_or(FieldId::Compress, draft.compress);

        let wants_subvolumes = form.on_or(FieldId::Subvolumes, draft.subvolumes.is_some());
        draft.subvolumes = match (wants_subvolumes, draft.subvolumes.take()) {
            (false, _) => None,
            (true, None) => Some(
                Subvolume::standard()
                    .into_iter()
                    .map(|subvolume| (subvolume.name, subvolume.mount))
                    .collect(),
            ),
            (true, Some(rows)) => Some(
                (0..=rows.len())
                    .map(|index| {
                        let kept = rows.get(index).cloned().unwrap_or_default();
                        let name = form.get(FieldId::SubvolumeName(index));
                        match name {
                            Some(_) => (
                                form.value(FieldId::SubvolumeName(index)).to_owned(),
                                form.value(FieldId::SubvolumeMount(index)).to_owned(),
                            ),
                            None => kept,
                        }
                    })
                    .filter(|(name, mount)| !name.is_empty() || !mount.is_empty())
                    .collect(),
            ),
        };
    }

    fn build(&self) -> Form {
        let draft = &self.draft;
        let mut fields = Vec::new();
        if let Target::New { free, .. } = self.target {
            fields.push(
                Field::text(FieldId::Size, "Size", draft.size.clone())
                    .placeholder(format!("all ({})", free.length())),
            );
        }
        fields.push(Field::radio(
            FieldId::Content,
            "Content",
            self.kinds
                .iter()
                .map(|kind| Choice::new(kind.label()))
                .collect(),
            self.kinds
                .iter()
                .position(|kind| *kind == draft.kind)
                .unwrap_or_default(),
        ));
        if draft.kind.is_btrfs() {
            fields.push(Field::checkbox(
                FieldId::Subvolumes,
                "Subvolumes",
                draft.subvolumes.is_some(),
            ));
        }
        if draft.kind.mounts() && !draft.uses_subvolumes() {
            fields.push(
                Field::text(FieldId::MountPoint, "Mount at", draft.mount.clone())
                    .placeholder("not mounted"),
            );
        }
        if draft.uses_subvolumes() {
            let rows = draft.rows();
            for index in 0..=rows.len() {
                let (name, mount) = rows.get(index).cloned().unwrap_or_default();
                fields.push(
                    Field::text(FieldId::SubvolumeName(index), "  Subvolume", name)
                        .placeholder("new subvolume"),
                );
                fields.push(
                    Field::text(FieldId::SubvolumeMount(index), "    mounted at", mount)
                        .placeholder("not mounted"),
                );
            }
        }
        if draft.kind.is_btrfs() {
            fields.push(Field::checkbox(
                FieldId::Compress,
                "Compress (zstd)",
                draft.compress,
            ));
        }
        if draft.kind.encrypts() {
            fields.push(Field::checkbox(
                FieldId::Encrypted,
                "Encrypt with LUKS2",
                draft.encrypt,
            ));
        }
        Form::new(fields, vec![ButtonId::Cancel, ButtonId::Apply])
    }
}

fn facts(partition: &Planned) -> String {
    let size = partition.extent.length();
    match &partition.was {
        Some(was) => format!("{size} · {}", was.describe()),
        None => format!("{size} · new"),
    }
}
