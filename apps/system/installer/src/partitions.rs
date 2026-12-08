use installer_core::{
    Amount, ByteSize, Content, Extent, Filesystem, Flaw, Format, Layout, LayoutError, Partition,
    Subvolume, is_mount_point, is_mountable, is_subvolume_name,
};
use rikka_app::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Create { disk: usize, free: Extent },
    InstallHere { disk: usize, free: Extent },
    Edit { disk: usize, number: u32 },
    Delete { disk: usize, number: u32 },
    UseWhole { disk: usize },
    Wipe { disk: usize },
    Revert { disk: usize },
}

pub(crate) enum Ran {
    Changed,
    Opened(Box<PartitionDialog>),
}

pub(crate) fn run(layout: &mut Layout, command: Command) -> Result<Ran, LayoutError> {
    match command {
        Command::Create { disk, free } => {
            Ok(Ran::Opened(Box::new(PartitionDialog::create(disk, free))))
        }
        Command::Edit { disk, number } => PartitionDialog::edit(layout, disk, number)
            .map(|dialog| Ran::Opened(Box::new(dialog)))
            .ok_or(LayoutError::Missing),
        Command::InstallHere { disk, free } => layout
            .install_into(disk, free, Filesystem::Btrfs, false)
            .map(|()| Ran::Changed),
        Command::Delete { disk, number } => layout.delete(disk, number).map(|()| Ran::Changed),
        Command::UseWhole { disk } => layout
            .suggest(disk, Filesystem::Btrfs, false)
            .map(|()| Ran::Changed),
        Command::Wipe { disk } => layout.wipe(disk).map(|()| Ran::Changed),
        Command::Revert { disk } => layout.revert(disk).map(|()| Ran::Changed),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    New { disk: usize, free: Extent },
    Existing { disk: usize, number: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Keep,
    Format(Filesystem),
}

impl Kind {
    pub(crate) fn mounts(self) -> bool {
        match self {
            Self::Keep => true,
            Self::Format(filesystem) => filesystem.mounts(),
        }
    }

    pub(crate) fn encrypts(self) -> bool {
        matches!(self, Self::Format(filesystem) if filesystem.encrypts())
    }

    pub(crate) fn is_btrfs(self) -> bool {
        self == Self::Format(Filesystem::Btrfs)
    }
}

#[derive(Debug)]
pub(crate) struct SubvolumeRow {
    pub(crate) name: TextDocument,
    pub(crate) mount: TextDocument,
}

impl SubvolumeRow {
    fn new(name: &str, mount: &str) -> SubvolumeRow {
        SubvolumeRow {
            name: TextDocument::new(name),
            mount: TextDocument::new(mount),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Size,
    Mount,
    SubvolumeName(usize),
    SubvolumeMount(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DialogIssue {
    Layout(LayoutError),
    Flaw(Flaw),
    UnnamedSubvolume,
}

#[derive(Debug)]
pub(crate) struct PartitionDialog {
    pub(crate) target: Target,
    pub(crate) kinds: Vec<Kind>,
    pub(crate) kept: Option<Partition>,
    pub(crate) kind: Kind,
    pub(crate) size: TextDocument,
    pub(crate) mount: TextDocument,
    pub(crate) encrypt: bool,
    pub(crate) compress: bool,
    pub(crate) subvolumes: Option<Vec<SubvolumeRow>>,
    pub(crate) attempted: bool,
    pub(crate) refusal: Option<LayoutError>,
}

impl PartitionDialog {
    fn create(disk: usize, free: Extent) -> Self {
        Self::new(
            Target::New { disk, free },
            None,
            Kind::Format(Filesystem::Btrfs),
            "",
        )
    }

    fn edit(layout: &Layout, disk: usize, number: u32) -> Option<Self> {
        let partition = layout.disks().get(disk)?.partition(number)?;
        let (kind, mount) = match &partition.content {
            Content::Keep { mount } => (Kind::Keep, mount.clone()),
            Content::Format(format) => (Kind::Format(format.filesystem), format.mount.clone()),
        };
        let mut dialog = Self::new(
            Target::Existing { disk, number },
            partition.was.clone(),
            kind,
            mount.as_deref().unwrap_or_default(),
        );
        if let Content::Format(format) = &partition.content {
            dialog.encrypt = format.encrypt;
            dialog.compress = format.compress || format.filesystem != Filesystem::Btrfs;
            dialog.subvolumes = (!format.subvolumes.is_empty()).then(|| {
                format
                    .subvolumes
                    .iter()
                    .map(|subvolume| SubvolumeRow::new(&subvolume.name, &subvolume.mount))
                    .collect()
            });
        }
        Some(dialog)
    }

    fn new(target: Target, kept: Option<Partition>, kind: Kind, mount: &str) -> Self {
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
        Self {
            target,
            kinds,
            kept,
            kind,
            size: TextDocument::new(""),
            mount: TextDocument::new(mount),
            encrypt: false,
            compress: true,
            subvolumes: None,
            attempted: false,
            refusal: None,
        }
    }

    pub(crate) fn choose_kind(&mut self, index: usize) {
        if let Some(kind) = self.kinds.get(index) {
            self.kind = *kind;
            self.refusal = None;
        }
    }

    pub(crate) fn use_subvolumes(&mut self, on: bool) {
        self.subvolumes = on.then(|| {
            Subvolume::standard()
                .iter()
                .map(|subvolume| SubvolumeRow::new(&subvolume.name, &subvolume.mount))
                .collect()
        });
    }

    pub(crate) fn add_subvolume(&mut self) {
        if let Some(rows) = &mut self.subvolumes {
            rows.push(SubvolumeRow::new("", ""));
        }
    }

    pub(crate) fn remove_subvolume(&mut self, index: usize) {
        if let Some(rows) = &mut self.subvolumes
            && index < rows.len()
        {
            rows.remove(index);
        }
    }

    pub(crate) fn uses_subvolumes(&self) -> bool {
        self.kind.is_btrfs() && self.subvolumes.is_some()
    }

    fn mount_point(&self) -> Option<String> {
        let mount = self.mount.text();
        let mount = mount.trim();
        (self.kind.mounts() && !self.uses_subvolumes() && !mount.is_empty())
            .then(|| mount.to_owned())
    }

    fn rows(&self) -> impl Iterator<Item = (usize, String, String)> + '_ {
        self.subvolumes
            .iter()
            .flatten()
            .enumerate()
            .map(|(index, row)| {
                (
                    index,
                    row.name.text().trim().to_owned(),
                    row.mount.text().trim().to_owned(),
                )
            })
    }

    fn content(&self) -> Content {
        match self.kind {
            Kind::Keep => Content::Keep {
                mount: self.mount_point(),
            },
            Kind::Format(filesystem) => Content::Format(Format {
                filesystem,
                encrypt: self.encrypt && filesystem.encrypts(),
                mount: self.mount_point(),
                compress: filesystem == Filesystem::Btrfs && self.compress,
                subvolumes: match self.uses_subvolumes() {
                    true => self
                        .rows()
                        .filter(|(_, name, _)| !name.is_empty())
                        .map(|(_, name, mount)| Subvolume::new(name, mount))
                        .collect(),
                    false => Vec::new(),
                },
            }),
        }
    }

    pub(crate) fn free(&self) -> Option<Extent> {
        match self.target {
            Target::New { free, .. } => Some(free),
            Target::Existing { .. } => None,
        }
    }

    fn size(&self, free: Extent) -> Result<ByteSize, LayoutError> {
        self.size
            .text()
            .parse::<Amount>()
            .and_then(|amount| amount.resolve(free.length()))
    }

    pub(crate) fn issues(&self) -> Vec<(Field, DialogIssue)> {
        if !self.attempted {
            return Vec::new();
        }
        let mut issues = Vec::new();
        if let Some(free) = self.free()
            && let Err(error) = self.size(free)
        {
            issues.push((Field::Size, DialogIssue::Layout(error)));
        }
        if let Some(mount) = self.mount_point() {
            if !is_mount_point(&mount) {
                issues.push((Field::Mount, DialogIssue::Flaw(Flaw::BadMount(mount))));
            } else if self.kind == Kind::Keep
                && let Some(kept) = &self.kept
            {
                let fstype = kept.filesystem.clone().unwrap_or_default();
                if !is_mountable(&fstype) {
                    let flaw = Flaw::CannotMount {
                        node: kept.node.clone(),
                        fstype,
                    };
                    issues.push((Field::Mount, DialogIssue::Flaw(flaw)));
                }
            }
        }
        if self.uses_subvolumes() {
            for (index, name, mount) in self.rows() {
                if name.is_empty() && !mount.is_empty() {
                    issues.push((Field::SubvolumeName(index), DialogIssue::UnnamedSubvolume));
                } else if !name.is_empty() && !is_subvolume_name(&name) {
                    let flaw = Flaw::BadSubvolume(name);
                    issues.push((Field::SubvolumeName(index), DialogIssue::Flaw(flaw)));
                }
                if !mount.is_empty() && !is_mount_point(&mount) {
                    let flaw = Flaw::BadMount(mount);
                    issues.push((Field::SubvolumeMount(index), DialogIssue::Flaw(flaw)));
                }
            }
        }
        issues
    }

    pub(crate) fn apply(&mut self, layout: &mut Layout) -> bool {
        self.attempted = true;
        if !self.issues().is_empty() {
            return false;
        }
        let applied = match (self.target, self.content()) {
            (Target::New { disk, free }, Content::Format(format)) => self
                .size(free)
                .and_then(|size| layout.create(disk, free, size, format))
                .map(drop),
            (Target::New { .. }, Content::Keep { .. }) => Err(LayoutError::NothingToKeep),
            (Target::Existing { disk, number }, content) => layout.change(disk, number, content),
        };
        match applied {
            Ok(()) => true,
            Err(refusal) => {
                self.refusal = Some(refusal);
                false
            }
        }
    }
}
