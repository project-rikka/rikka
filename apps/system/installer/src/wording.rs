use installer_core::{
    AmountIssue, BOOT_MINIMUM, BOOT_MOUNT, ByteSize, Change, Disk, DiskKind, EFI_MOUNT, Flaw,
    Issue, LayoutError, Method, NameIssue, Partition, PartitionType, STORE_MINIMUM, SecretKind,
    Start, Step, Strength, Table,
};
use installer_sys::{Blocker, Stage};
use rikka_app::prelude::*;
use rikka_languages::Language;

use crate::partitions::{DialogIssue, Kind};

pub(crate) fn size(size: ByteSize) -> String {
    rikka_format::format_bytes(size.bytes())
}

pub(crate) fn step(step: Step) -> Label {
    match step {
        Step::Welcome => tr!("installer.step.welcome"),
        Step::Restore => tr!("installer.step.restore"),
        Step::Network => tr!("installer.step.network"),
        Step::Region => tr!("installer.step.region"),
        Step::Storage => tr!("installer.step.storage"),
        Step::Account => tr!("installer.step.account"),
        Step::Apps => tr!("installer.step.apps"),
        Step::System => tr!("installer.step.system"),
        Step::Summary => tr!("installer.step.summary"),
        Step::Install => tr!("installer.step.install"),
    }
}

pub(crate) fn step_title(step: Step) -> Label {
    match step {
        Step::Welcome => tr!("installer.welcome.title"),
        Step::Restore => tr!("installer.restore.title"),
        Step::Network => tr!("installer.network.title"),
        Step::Region => tr!("installer.region.title"),
        Step::Storage => tr!("installer.storage.title"),
        Step::Account => tr!("installer.account.title"),
        Step::Apps => tr!("installer.apps.title"),
        Step::System => tr!("installer.system.title"),
        Step::Summary => tr!("installer.summary.title"),
        Step::Install => tr!("installer.install.title"),
    }
}

pub(crate) fn step_summary(step: Step) -> Label {
    match step {
        Step::Welcome => tr!("installer.welcome.summary"),
        Step::Restore => tr!("installer.restore.summary"),
        Step::Network => tr!("installer.network.summary"),
        Step::Region => tr!("installer.region.summary"),
        Step::Storage => tr!("installer.storage.summary"),
        Step::Account => tr!("installer.account.summary"),
        Step::Apps => tr!("installer.apps.summary"),
        Step::System => tr!("installer.system.summary"),
        Step::Summary => tr!("installer.summary.summary"),
        Step::Install => tr!("installer.install.summary"),
    }
}

pub(crate) fn start(start: Start) -> (Label, Label) {
    match start {
        Start::Fresh => (
            tr!("installer.welcome.fresh"),
            tr!("installer.welcome.fresh-detail"),
        ),
        Start::Backup => (
            tr!("installer.welcome.backup"),
            tr!("installer.welcome.backup-detail"),
        ),
        Start::Repository => (
            tr!("installer.welcome.repository"),
            tr!("installer.welcome.repository-detail"),
        ),
    }
}

pub(crate) fn language_name(tag: &str, fallback: &str) -> String {
    Language::lookup(tag).map_or_else(
        || fallback.to_owned(),
        |language| language.native_name().to_owned(),
    )
}

pub(crate) fn method(method: Method) -> Label {
    match method {
        Method::Erase => tr!("installer.storage.erase"),
        Method::Alongside => tr!("installer.storage.alongside"),
        Method::Manual => tr!("installer.storage.manual"),
    }
}

pub(crate) fn kind(kind: Kind) -> Label {
    match kind {
        Kind::Keep => tr!("installer.partition.keep"),
        Kind::Format(filesystem) => filesystem.label().into(),
    }
}

pub(crate) fn disk_kind(kind: DiskKind) -> Label {
    match kind {
        DiskKind::Nvme => "NVMe".into(),
        DiskKind::Ssd => "SSD".into(),
        DiskKind::Rotational => "HDD".into(),
        DiskKind::Removable => tr!("installer.disk.removable"),
        DiskKind::Virtual => tr!("installer.disk.virtual"),
        DiskKind::Unknown => tr!("installer.disk.unknown"),
    }
}

pub(crate) fn zone(zone: &str) -> String {
    zone.replace('_', " ")
}

pub(crate) fn disk_name(disk: &Disk) -> String {
    match disk.model.is_empty() {
        true => disk_kind(disk.kind).to_string(),
        false => disk.model.clone(),
    }
}

pub(crate) fn table(table: &Table) -> Label {
    match table {
        Table::Gpt { .. } => "GPT".into(),
        Table::Foreign { label } if label == "dos" => "MBR".into(),
        Table::Foreign { label } => label.as_str().into(),
        Table::Blank => tr!("installer.disk.blank"),
    }
}

pub(crate) fn partition_type(kind: &PartitionType) -> Label {
    match kind {
        PartitionType::Esp => tr!("installer.partition.esp"),
        PartitionType::Xbootldr => tr!("installer.partition.xbootldr"),
        PartitionType::Swap => tr!("installer.partition.swap"),
        PartitionType::LinuxRoot => tr!("installer.partition.linux-root"),
        PartitionType::LinuxHome => tr!("installer.partition.linux-home"),
        PartitionType::LinuxFilesystem => tr!("installer.partition.linux"),
        PartitionType::Luks => "LUKS".into(),
        PartitionType::MicrosoftReserved => tr!("installer.partition.microsoft-reserved"),
        PartitionType::MicrosoftData => tr!("installer.partition.windows"),
        PartitionType::WindowsRecovery => tr!("installer.partition.windows-recovery"),
        PartitionType::Other(_) => tr!("installer.partition.other"),
    }
}

pub(crate) fn volume(partition: &Partition) -> String {
    match (&partition.filesystem, partition.label.is_empty()) {
        (Some(filesystem), false) => format!("{filesystem} “{}”", partition.label),
        (Some(filesystem), true) => filesystem.clone(),
        (None, _) => partition_type(&partition.kind).to_string(),
    }
}

pub(crate) fn partition(partition: &Partition) -> String {
    let kind = partition_type(&partition.kind).to_string();
    match partition.filesystem {
        Some(_) => format!("{kind} · {}", volume(partition)),
        None => kind,
    }
}

pub(crate) fn change(change: &Change) -> Label {
    match change {
        Change::NewTable { disk, erases: true } => {
            tr!("installer.change.erase-table", disk = disk.as_str())
        }
        Change::NewTable {
            disk,
            erases: false,
        } => tr!("installer.change.new-table", disk = disk.as_str()),
        Change::Delete(partition) => tr!(
            "installer.change.delete",
            node = partition.node.as_str(),
            what = &self::partition(partition),
            size = &size(partition.extent.length())
        ),
        Change::Create {
            node,
            size: made,
            kind,
        } => tr!(
            "installer.change.create",
            node = node.as_str(),
            size = &size(*made),
            kind = &partition_type(kind).to_string()
        ),
        Change::Retype { node, kind } => tr!(
            "installer.change.retype",
            node = node.as_str(),
            kind = &partition_type(kind).to_string()
        ),
        Change::Format {
            node,
            filesystem,
            encrypt: true,
            ..
        } => tr!(
            "installer.change.format-encrypted",
            node = node.as_str(),
            filesystem = filesystem.label()
        ),
        Change::Format {
            node,
            filesystem,
            encrypt: false,
            ..
        } => tr!(
            "installer.change.format",
            node = node.as_str(),
            filesystem = filesystem.label()
        ),
        Change::Mount {
            node,
            point,
            subvolume: Some(subvolume),
        } => tr!(
            "installer.change.mount-subvolume",
            node = node.as_str(),
            subvolume = subvolume.as_str(),
            point = point.as_str()
        ),
        Change::Mount {
            node,
            point,
            subvolume: None,
        } => tr!(
            "installer.change.mount",
            node = node.as_str(),
            point = point.as_str()
        ),
    }
}

pub(crate) fn stage(stage: Stage) -> Label {
    match stage {
        Stage::Partition => tr!("installer.stage.partition"),
        Stage::Encrypt => tr!("installer.stage.encrypt"),
        Stage::Format => tr!("installer.stage.format"),
        Stage::Mount => tr!("installer.stage.mount"),
        Stage::Scan => tr!("installer.stage.scan"),
        Stage::Configure => tr!("installer.stage.configure"),
        Stage::Install => tr!("installer.stage.install"),
        Stage::Handover => tr!("installer.stage.handover"),
        Stage::Finish => tr!("installer.stage.finish"),
    }
}

pub(crate) fn blocker(blocker: &Blocker) -> Label {
    match blocker {
        Blocker::NotUefi => tr!("installer.blocker.uefi"),
        Blocker::NotRoot => tr!("installer.blocker.root"),
        Blocker::MissingTools(tools) => {
            tr!("installer.blocker.tools", tools = &tools.join(", "))
        }
        Blocker::LowMemory(memory) => tr!("installer.blocker.memory", memory = &size(*memory)),
        Blocker::NoCatalog(reason) => {
            tr!("installer.blocker.catalog", reason = reason.as_str())
        }
    }
}

pub(crate) fn strength(strength: Strength) -> Label {
    match strength {
        Strength::Weak => tr!("installer.account.weak"),
        Strength::Fair => tr!("installer.account.fair"),
        Strength::Good => tr!("installer.account.good"),
        Strength::Strong => tr!("installer.account.strong"),
    }
}

fn secret(kind: SecretKind) -> Label {
    match kind {
        SecretKind::Passphrase => tr!("installer.secret.passphrase"),
        SecretKind::Password => tr!("installer.secret.password"),
        SecretKind::RootPassword => tr!("installer.secret.root-password"),
    }
}

#[derive(Clone, Copy)]
enum Named {
    Host,
    User,
}

fn name(named: Named, issue: &NameIssue) -> Label {
    let what = match named {
        Named::Host => tr!("installer.account.hostname"),
        Named::User => tr!("installer.account.username"),
    }
    .to_string();
    match (issue, named) {
        (NameIssue::Empty, _) => tr!("installer.name.empty", what = &what),
        (NameIssue::TooLong { limit }, _) => {
            tr!("installer.name.too-long", what = &what, limit = *limit)
        }
        (NameIssue::Dot, _) => tr!("installer.name.dot", what = &what),
        (NameIssue::Characters, Named::Host) => tr!("installer.name.host-characters"),
        (NameIssue::Characters, Named::User) => tr!("installer.name.user-characters"),
        (NameIssue::EdgeHyphen, _) => tr!("installer.name.hyphen", what = &what),
        (NameIssue::FirstCharacter, _) => tr!("installer.name.first"),
        (NameIssue::Reserved(taken), _) => tr!("installer.name.reserved", name = taken.as_str()),
    }
}

pub(crate) fn issue(issue: &Issue) -> Label {
    match issue {
        Issue::NoBackupPath => tr!("installer.issue.backup-path"),
        Issue::NoBackupPassphrase => tr!("installer.issue.backup-passphrase"),
        Issue::NoRepository => tr!("installer.issue.repository"),
        Issue::RestoreFailed(reason) => {
            tr!("installer.issue.restore-failed", reason = reason.as_str())
        }
        Issue::RestoreUnread => tr!("installer.issue.restore-unread"),
        Issue::Offline => tr!("installer.issue.offline"),
        Issue::NoTimezone => tr!("installer.issue.timezone"),
        Issue::Layout(error) => layout(error),
        Issue::Flaw(flaw) => self::flaw(flaw),
        Issue::EmptySecret(kind) => {
            tr!(
                "installer.issue.empty-secret",
                what = &secret(*kind).to_string()
            )
        }
        Issue::UnmatchedSecret(kind) => {
            tr!(
                "installer.issue.unmatched-secret",
                what = &secret(*kind).to_string()
            )
        }
        Issue::Hostname(issue) => name(Named::Host, issue),
        Issue::Username(issue) => name(Named::User, issue),
        Issue::UnfreeDriver => tr!("installer.issue.unfree"),
        Issue::NoCatalog => tr!("installer.issue.catalog"),
    }
}

pub(crate) fn layout(error: &LayoutError) -> Label {
    match error {
        LayoutError::NoDisk => tr!("installer.layout.no-disk"),
        LayoutError::Busy { disk } => tr!("installer.layout.busy", disk = disk.as_str()),
        LayoutError::NotGpt { disk, table } => tr!(
            "installer.layout.not-gpt",
            disk = disk.as_str(),
            table = &self::table(table).to_string()
        ),
        LayoutError::TooSmall {
            disk,
            size: has,
            needed,
        } => tr!(
            "installer.layout.too-small",
            disk = disk.as_str(),
            size = &size(*has),
            needed = &size(*needed)
        ),
        LayoutError::NoRoom { free } => tr!("installer.layout.no-room", free = &size(*free)),
        LayoutError::Tiny => tr!("installer.layout.tiny"),
        LayoutError::Full { disk } => tr!("installer.layout.full", disk = disk.as_str()),
        LayoutError::Missing => tr!("installer.layout.missing"),
        LayoutError::NothingToKeep => tr!("installer.layout.nothing-to-keep"),
        LayoutError::BadAmount(AmountIssue::Percent) => tr!("installer.amount.percent"),
        LayoutError::BadAmount(AmountIssue::Number) => tr!("installer.amount.number"),
        LayoutError::BadAmount(AmountIssue::NoUnit) => tr!("installer.amount.no-unit"),
        LayoutError::BadAmount(AmountIssue::Unit) => tr!("installer.amount.unit"),
    }
}

pub(crate) fn flaw(flaw: &Flaw) -> Label {
    match flaw {
        Flaw::NoRoot => tr!("installer.flaw.no-root"),
        Flaw::NoEsp => tr!("installer.flaw.no-esp", boot = BOOT_MOUNT, efi = EFI_MOUNT),
        Flaw::EfiWithoutBoot => tr!(
            "installer.flaw.efi-without-boot",
            boot = BOOT_MOUNT,
            efi = EFI_MOUNT
        ),
        Flaw::BootNotFat(point) => tr!("installer.flaw.boot-not-fat", point = point.as_str()),
        Flaw::BootEncrypted(point) => {
            tr!("installer.flaw.boot-encrypted", point = point.as_str())
        }
        Flaw::BootTooSmall {
            size: has,
            split: true,
        } => tr!(
            "installer.flaw.boot-too-small",
            boot = BOOT_MOUNT,
            size = &size(*has),
            minimum = &size(BOOT_MINIMUM)
        ),
        Flaw::BootTooSmall {
            size: has,
            split: false,
        } => tr!(
            "installer.flaw.esp-too-small",
            boot = BOOT_MOUNT,
            efi = EFI_MOUNT,
            size = &size(*has),
            minimum = &size(BOOT_MINIMUM)
        ),
        Flaw::NotSystemFilesystem { point, fstype } => tr!(
            "installer.flaw.not-system",
            point = point.as_str(),
            fstype = fstype.as_str()
        ),
        Flaw::StoreTooSmall(has) => tr!(
            "installer.flaw.store-too-small",
            size = &size(*has),
            minimum = &size(STORE_MINIMUM)
        ),
        Flaw::DuplicateMount(point) => tr!("installer.flaw.duplicate", point = point.as_str()),
        Flaw::BadMount(point) => tr!("installer.flaw.bad-mount", point = point.as_str()),
        Flaw::BadSubvolume(name) => tr!("installer.flaw.bad-subvolume", name = name.as_str()),
        Flaw::MountAndSubvolumes(node) => {
            tr!("installer.flaw.mount-and-subvolumes", node = node.as_str())
        }
        Flaw::CannotMount { node, fstype } => tr!(
            "installer.flaw.cannot-mount",
            node = node.as_str(),
            fstype = fstype.as_str()
        ),
        Flaw::FatEncrypted(node) => tr!("installer.flaw.fat-encrypted", node = node.as_str()),
    }
}

pub(crate) fn dialog_issue(issue: &DialogIssue) -> Label {
    match issue {
        DialogIssue::Layout(error) => layout(error),
        DialogIssue::Flaw(flaw) => self::flaw(flaw),
        DialogIssue::UnnamedSubvolume => tr!("installer.partition.unnamed-subvolume"),
    }
}
