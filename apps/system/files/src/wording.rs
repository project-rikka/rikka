use std::time::Duration;

use files_convert::{ModelFormat, MovieFormat, Quality, Scale, SoundFormat, Target};
use files_core::{SortKey, ViewMode};
use files_drives::{Content, Disk, Volume};
use files_format::{FileSystem, KIB, LabelError, MIB};
use files_media::{Image, Layout, Method, Outcome, Phase as MediaPhase, Status};
use files_places::{Group, Place, PlaceIcon};
use files_vfs::Error;
use rikka_app::prelude::*;
use rikka_file_operations::{Action, Kind, Phase, Progress, TaskKind};
use rikka_format::{format_bytes, format_duration};

use crate::media::{Blocker, Page, Run};

pub(crate) fn view_mode(mode: ViewMode) -> Label {
    match mode {
        ViewMode::Icons => tr!("files.view.icons"),
        ViewMode::Details => tr!("files.view.details"),
    }
}

pub(crate) fn sort_key(key: SortKey) -> Label {
    match key {
        SortKey::Name => tr!("files.column.name"),
        SortKey::Modified => tr!("files.column.modified"),
        SortKey::Kind => tr!("files.column.kind"),
        SortKey::Size => tr!("files.column.size"),
    }
}

pub(crate) fn failure(error: &Error) -> String {
    match error {
        Error::NotFound { at } => tr!("files.error.not-found", name = &at.name()).to_string(),
        Error::Denied { at } => tr!("files.error.denied", name = &at.name()).to_string(),
        Error::Exists { at } => tr!("files.error.exists", name = &at.name()).to_string(),
        Error::WrongKind { at, expected } => {
            tr!(wrong_kind_key(*expected), name = &at.name()).to_string()
        }
        Error::NotEmpty { at } => tr!("files.error.not-empty", name = &at.name()).to_string(),
        Error::NoSpace { at } => tr!("files.error.no-space", name = &at.name()).to_string(),
        Error::IntoItself { at } => tr!("files.error.into-itself", name = &at.name()).to_string(),
        Error::BadName { name } if name.is_empty() => tr!("files.error.empty-name").to_string(),
        Error::BadName { name } => tr!("files.error.bad-name", name = name).to_string(),
        Error::NoBackend { at } => tr!("files.error.no-backend", scheme = at.scheme()).to_string(),
        Error::Unsupported { at, action } => {
            tr!(unsupported(*action), name = &at.name()).to_string()
        }
        Error::Locked { at, wrong: false } => {
            tr!("files.error.locked", name = &at.name()).to_string()
        }
        Error::Locked { at, wrong: true } => {
            tr!("files.error.wrong-password", name = &at.name()).to_string()
        }
        Error::Cancelled => tr!("files.error.cancelled").to_string(),
        Error::Other { at, message } => {
            tr!("files.error.other", name = &at.name(), message = message).to_string()
        }
        other => tr!("files.error.unknown", name = &other.to_string()).to_string(),
    }
}

fn wrong_kind_key(expected: Kind) -> &'static str {
    match expected {
        Kind::Folder => "files.error.wrong-kind.folder",
        Kind::File => "files.error.wrong-kind.file",
    }
}

fn unsupported(action: Action) -> &'static str {
    match action {
        Action::Anything => "files.error.unsupported.anything",
        Action::Create => "files.error.unsupported.create",
        Action::Rename => "files.error.unsupported.rename",
        Action::Trash => "files.error.unsupported.trash",
        Action::Write => "files.error.unsupported.write",
        Action::Move => "files.error.unsupported.move",
        Action::Restore => "files.error.unsupported.restore",
    }
}

pub(crate) fn new_name(folder: bool) -> String {
    tr!(if folder {
        "files.new.folder"
    } else {
        "files.new.file"
    })
    .to_string()
}

pub(crate) fn launch(error: &rikka_open::Error) -> String {
    tr!("files.error.launch", reason = &error.to_string()).to_string()
}

pub(crate) fn bookmarks(error: &std::io::Error) -> String {
    tr!("files.error.bookmarks", reason = &error.to_string()).to_string()
}

pub(crate) fn wallpaper(error: &files_wallpaper::Error) -> String {
    tr!("files.error.wallpaper", reason = &error.to_string()).to_string()
}

pub(crate) fn job(kind: TaskKind) -> String {
    tr!(match kind {
        TaskKind::Copy => "files.job.copy",
        TaskKind::Move => "files.job.move",
        TaskKind::Trash => "files.job.trash",
        TaskKind::Delete => "files.job.delete",
        TaskKind::Restore => "files.job.restore",
        TaskKind::Compress => "files.job.compress",
        TaskKind::Extract => "files.job.extract",
        TaskKind::Convert => "files.job.convert",
    })
    .to_string()
}

pub(crate) fn undo(kind: files_undo::Kind) -> Label {
    tr!(match kind {
        files_undo::Kind::Copy => "files.undo.copy",
        files_undo::Kind::Move => "files.undo.move",
        files_undo::Kind::Rename => "files.undo.rename",
        files_undo::Kind::Trash => "files.undo.trash",
        files_undo::Kind::Restore => "files.undo.restore",
        files_undo::Kind::NewFolder => "files.undo.new-folder",
        files_undo::Kind::NewFile => "files.undo.new-file",
    })
}

pub(crate) fn redo(kind: files_undo::Kind) -> Label {
    tr!(match kind {
        files_undo::Kind::Copy => "files.redo.copy",
        files_undo::Kind::Move => "files.redo.move",
        files_undo::Kind::Rename => "files.redo.rename",
        files_undo::Kind::Trash => "files.redo.trash",
        files_undo::Kind::Restore => "files.redo.restore",
        files_undo::Kind::NewFolder => "files.redo.new-folder",
        files_undo::Kind::NewFile => "files.redo.new-file",
    })
}

pub(crate) fn place(place: &Place) -> String {
    if let Some(volume) = &place.volume {
        return self::volume(volume);
    }
    match &place.name {
        Some(name) => name.clone(),
        None => tr!(special_place_key(place.icon)).to_string(),
    }
}

pub(crate) fn volume(volume: &Volume) -> String {
    if let Some(label) = &volume.label {
        return label.clone();
    }
    if volume.content == Content::Unformatted {
        return tr!(
            "files.places.unformatted",
            size = &format_bytes(volume.size)
        )
        .to_string();
    }
    if volume.is_root {
        return tr!("files.places.system").to_string();
    }
    if let Some(drive) = &volume.drive {
        return drive.clone();
    }
    if volume.size > 0 {
        return tr!("files.places.volume", size = &format_bytes(volume.size)).to_string();
    }
    volume.device.to_string_lossy().into_owned()
}

fn special_place_key(icon: PlaceIcon) -> &'static str {
    match icon {
        PlaceIcon::Trash => "files.places.trash",
        _ => "files.places.home",
    }
}

pub(crate) fn group(group: Group) -> Option<String> {
    match group {
        Group::Personal => None,
        Group::Pinned => Some(tr!("files.places.pinned").to_string()),
        Group::Devices => Some(tr!("files.places.devices").to_string()),
    }
}

pub(crate) fn device(error: &files_drives::Error) -> String {
    use files_drives::Error as Refusal;
    match error {
        Refusal::Unavailable => tr!("files.device.unavailable").to_string(),
        Refusal::NotAuthorized => tr!("files.device.not-authorized").to_string(),
        Refusal::Busy => tr!("files.device.busy").to_string(),
        Refusal::NotSupported => tr!("files.device.not-supported").to_string(),
        Refusal::AlreadyMounted => tr!("files.device.already-mounted").to_string(),
        Refusal::NotMounted => tr!("files.device.not-mounted").to_string(),
        Refusal::WrongPassphrase => tr!("files.device.wrong-passphrase").to_string(),
        Refusal::Gone => tr!("files.device.gone").to_string(),
        Refusal::System => tr!("files.device.system").to_string(),
        Refusal::Unrecognized => tr!("files.device.unrecognized").to_string(),
        Refusal::Open { message, .. } => tr!("files.device.open", message = message).to_string(),
        Refusal::Refused { message } => tr!("files.device.refused", message = message).to_string(),
    }
}

pub(crate) fn disk(disk: &Disk) -> String {
    match &disk.name {
        Some(name) => name.clone(),
        None => tr!("files.places.drive", size = &format_bytes(disk.size)).to_string(),
    }
}

pub(crate) fn disk_detail(disk: &Disk) -> String {
    tr!(
        "files.media.disk-detail",
        size = &format_bytes(disk.size),
        device = &disk.device.display().to_string(),
    )
    .to_string()
}

pub(crate) fn disk_summary(disk: &Disk) -> String {
    tr!(
        "files.media.disk-summary",
        name = &self::disk(disk),
        size = &format_bytes(disk.size),
        device = &disk.device.display().to_string(),
    )
    .to_string()
}

pub(crate) fn backup_name(disk: &Disk) -> String {
    let stem = disk.label.clone().unwrap_or_else(|| self::disk(disk));
    let name = format!("{stem}.{}", files_media::BackupFormat::Zstd.extension());
    rikka_format::safe_file_name(&name).unwrap_or(name)
}

pub(crate) fn too_small_to_format() -> String {
    tr!("files.format.too-small").to_string()
}

pub(crate) fn label_error(error: &LabelError) -> String {
    match error {
        LabelError::TooLong { limit } => tr!("files.format.label-too-long", limit = *limit),
        LabelError::Forbidden(character) => tr!(
            "files.format.label-forbidden",
            character = &character.to_string()
        ),
    }
    .to_string()
}

pub(crate) fn filesystem_offer(filesystem: FileSystem, missing: bool) -> Label {
    match missing {
        true => tr!("files.format.offer-missing", name = filesystem.name()),
        false => Label::from(filesystem.name()),
    }
}

pub(crate) fn cluster(bytes: u32) -> String {
    let bytes = u64::from(bytes);
    match bytes {
        bytes if bytes < KIB => tr!("files.format.cluster-bytes", count = bytes),
        bytes if bytes < MIB => tr!("files.format.cluster-kib", count = bytes / KIB),
        bytes => tr!("files.format.cluster-mib", count = bytes / MIB),
    }
    .to_string()
}

pub(crate) fn default_cluster(bytes: Option<u32>) -> String {
    match bytes {
        Some(bytes) => tr!("files.format.cluster-default-sized", size = &cluster(bytes)),
        None => tr!("files.format.cluster-default"),
    }
    .to_string()
}

pub(crate) fn format_summary(filesystem: FileSystem, label: &str, quick: bool) -> String {
    let label = match label.is_empty() {
        true => tr!("files.format.label-none").to_string(),
        false => label.to_owned(),
    };
    tr!(
        match quick {
            true => "files.format.summary-quick",
            false => "files.format.summary-full",
        },
        filesystem = filesystem.name(),
        label = &label,
    )
    .to_string()
}

pub(crate) fn image_detail(image: &Image) -> String {
    let kind = tr!(match (image.layout, image.method()) {
        (Layout::Iso { .. }, Method::Extract) => "files.media.kind-uefi-iso",
        (Layout::Partitioned, _)
            if image
                .path
                .file_name()
                .is_some_and(|name| files_media::is_disc_image(&name.to_string_lossy())) =>
        {
            "files.media.kind-hybrid-iso"
        }
        (Layout::Iso { .. }, Method::Raw) => "files.media.kind-iso",
        _ => "files.media.kind-disk",
    });
    let label = image.label.as_deref().unwrap_or_default();
    match (image.compression, label.is_empty()) {
        (Some(_), _) => tr!(
            "files.media.image-compressed",
            size = &format_bytes(image.size),
            kind = &kind.to_string(),
        ),
        (None, true) => tr!(
            "files.media.image-detail",
            size = &format_bytes(image.size),
            kind = &kind.to_string(),
        ),
        (None, false) => tr!(
            "files.media.image-labelled",
            size = &format_bytes(image.size),
            kind = &kind.to_string(),
            label = label,
        ),
    }
    .to_string()
}

pub(crate) fn blocker(blocker: Blocker) -> Label {
    match blocker {
        Blocker::TooSmall => tr!("files.media.too-small"),
        Blocker::ReadOnly => tr!("files.media.read-only"),
        Blocker::Busy => tr!("files.media.busy"),
        Blocker::HoldsTarget => tr!("files.media.holds-target"),
    }
}

pub(crate) fn chooser_failure(reason: &str) -> String {
    tr!("files.media.chooser-failed", reason = reason).to_string()
}

pub(crate) fn media_failure(error: &files_media::Error) -> String {
    use files_media::Error as Failure;
    match error {
        Failure::Drive(error) => device(error),
        Failure::Read(reason) => tr!("files.media.error.read", reason = reason).to_string(),
        Failure::Write(reason) => tr!("files.media.error.write", reason = reason).to_string(),
        Failure::ReadBack(reason) => {
            tr!("files.media.error.read-back", reason = reason).to_string()
        }
        Failure::Output(reason) => tr!("files.media.error.output", reason = reason).to_string(),
        Failure::TooLarge { image, capacity } => tr!(
            "files.media.error.too-large",
            image = &format_bytes(*image),
            capacity = &format_bytes(*capacity),
        )
        .to_string(),
        Failure::Mismatch { offset } => tr!(
            "files.media.error.mismatch",
            offset = &format_bytes(*offset),
        )
        .to_string(),
        Failure::FileMismatch { name } => {
            tr!("files.media.error.file-mismatch", name = name).to_string()
        }
        Failure::NoBootLoader => tr!("files.media.error.no-loader").to_string(),
        Failure::TooLargeForFat32 { name } => {
            tr!("files.media.error.too-large-file", name = name).to_string()
        }
        Failure::Unsplittable { name, reason } => tr!(
            "files.media.error.unsplittable",
            name = name,
            reason = reason
        )
        .to_string(),
        Failure::Wim(reason) => tr!("files.media.error.wim", reason = reason).to_string(),
        Failure::Cancelled => tr!("files.error.cancelled").to_string(),
        Failure::Start(reason) => tr!("files.media.error.start", reason = reason).to_string(),
    }
}

pub(crate) fn media_phase_key(run: &Run, phase: MediaPhase) -> &'static str {
    match (run.page, phase) {
        (_, MediaPhase::Preparing) => "files.media.phase.preparing",
        (_, MediaPhase::Formatting) => "files.media.phase.formatting",
        (Page::Write, MediaPhase::Writing) if run.method == Some(Method::Extract) => {
            "files.media.phase.copying"
        }
        (Page::Write, MediaPhase::Writing) => "files.media.phase.writing",
        (Page::Backup, MediaPhase::Writing) => "files.media.phase.reading",
        (_, MediaPhase::Syncing) => "files.media.phase.syncing",
        (_, MediaPhase::Verifying) => "files.media.phase.verifying",
    }
}

pub(crate) fn media_phase(run: &Run, phase: MediaPhase) -> Label {
    tr!(media_phase_key(run, phase))
}

pub(crate) fn media_progress(status: &Status) -> String {
    let done = format_bytes(status.done);
    let amount = match status.total {
        Some(total) => tr!(
            "files.media.amount",
            done = &done,
            total = &format_bytes(total)
        ),
        None => tr!("files.media.amount-open", done = &done),
    };
    let mut line = amount.to_string();
    if let Some(rate) = status.rate {
        let rate = tr!("files.media.rate", rate = &format_bytes(rate as u64)).to_string();
        line = tr!("files.media.joined", first = &line, second = &rate).to_string();
    }
    if let Some(remaining) = status.remaining() {
        let remaining = tr!(
            "files.media.remaining",
            time = &format_duration(round_up_seconds(remaining)),
        )
        .to_string();
        line = tr!("files.media.joined", first = &line, second = &remaining).to_string();
    }
    line
}

fn round_up_seconds(duration: Duration) -> Duration {
    Duration::from_secs(duration.as_secs() + u64::from(duration.subsec_nanos() > 0))
}

pub(crate) fn media_heading(page: Page, outcome: &Outcome) -> Label {
    tr!(match (page, outcome) {
        (Page::Write, Outcome::Finished) => "files.media.done-write",
        (Page::Backup, Outcome::Finished) => "files.media.done-backup",
        (_, Outcome::Cancelled) => "files.media.cancelled",
        (Page::Write, Outcome::Failed(_)) => "files.media.failed-write",
        (Page::Backup, Outcome::Failed(_)) => "files.media.failed-backup",
    })
}

pub(crate) fn media_detail(page: Page, disk: &Disk, outcome: &Outcome) -> Option<String> {
    match (page, outcome) {
        (_, Outcome::Finished) => Some(disk_summary(disk)),
        (Page::Write, Outcome::Cancelled) => Some(tr!("files.media.cancelled-write").to_string()),
        (Page::Backup, Outcome::Cancelled) => None,
        (_, Outcome::Failed(error)) => Some(media_failure(error)),
    }
}

pub(crate) fn abort_detail(page: Option<Page>) -> String {
    tr!(match page {
        Some(Page::Backup) => "files.media.abort-backup",
        _ => "files.media.abort-write",
    })
    .to_string()
}

pub(crate) fn kind(described: Option<String>, extension: Option<String>) -> String {
    if let Some(described) = described {
        return described;
    }
    match extension {
        Some(extension) => tr!(
            "files.kind.extension",
            extension = &extension.to_uppercase()
        )
        .to_string(),
        None => tr!("files.kind.generic").to_string(),
    }
}

fn exact(count: u64) -> String {
    tr!(
        "files.size.bytes",
        count = count,
        grouped = &rikka_format::group_digits(&count.to_string()),
    )
    .to_string()
}

pub(crate) fn size_detailed(size: u64) -> String {
    tr!(
        "files.size.detailed",
        rounded = &format_bytes(size),
        exact = &self::exact(size),
    )
    .to_string()
}

pub(crate) fn catalogs() -> rikka_i18n::I18nBuilder {
    rikka_i18n::embedded!()
}

pub(crate) fn job_status(kind: TaskKind, progress: &Progress) -> String {
    let task = job(kind);
    match progress.phase {
        Phase::Preparing => tr!("files.job.preparing", task = &task),
        _ => tr!(
            "files.job.progress",
            task = &task,
            done = progress.items_done,
            total = progress.items_total,
        ),
    }
    .to_string()
}

pub(crate) fn conversion(target: Target) -> Label {
    match target {
        Target::Picture(format) => Label::from(format.name()),
        Target::Shrink(scale) => self::scale(scale),
        Target::StripMetadata => tr!("files.convert.strip"),
        Target::Sound(format) | Target::Extract(format) => Label::from(sound(format)),
        Target::Movie(format) => match format {
            MovieFormat::Mp4 => Label::from("MP4 (H.264)"),
            MovieFormat::WebM => Label::from("WebM (VP9)"),
            MovieFormat::Mkv => Label::from("MKV"),
            MovieFormat::Gif => tr!("files.convert.animation"),
        },
        Target::Model(format) => Label::from(match format {
            ModelFormat::Glb => "GLB",
            ModelFormat::Gltf => "glTF",
            ModelFormat::Fbx => "FBX",
            ModelFormat::Pmx => "PMX",
            ModelFormat::Vrm => "VRM 1.0",
            ModelFormat::Unity => "Unity / VRChat",
            ModelFormat::Rk3d => "RK3D",
        }),
    }
}

pub(crate) fn conversion_choice(target: Target) -> Label {
    match target {
        Target::Extract(format) => tr!("files.convert.sound-only", format = sound(format)),
        other => conversion(other),
    }
}

fn sound(format: SoundFormat) -> &'static str {
    match format {
        SoundFormat::Mp3 => "MP3",
        SoundFormat::Aac => "M4A (AAC)",
        SoundFormat::Opus => "Opus",
        SoundFormat::Vorbis => "Ogg Vorbis",
        SoundFormat::Flac => "FLAC",
        SoundFormat::Alac => "M4A (ALAC)",
        SoundFormat::Wav => "WAV",
    }
}

pub(crate) fn quality(quality: Quality) -> Label {
    match quality {
        Quality::Standard => tr!("files.convert.quality-standard"),
        Quality::High => tr!("files.convert.quality-high"),
        Quality::Best => tr!("files.convert.quality-best"),
    }
}

pub(crate) fn scale(scale: Scale) -> Label {
    match scale {
        Scale::Original => tr!("files.convert.size-original"),
        Scale::Half => tr!("files.convert.size-half"),
        Scale::LongestSide(side) => tr!("files.convert.size-side", size = side),
        Scale::ShortSide(lines) => tr!("files.convert.size-lines", size = lines),
    }
}

pub(crate) fn conversion_suffix(target: Target) -> String {
    match target {
        Target::Shrink(Scale::Half) => tr!("files.convert.suffix-half"),
        Target::Shrink(Scale::LongestSide(side) | Scale::ShortSide(side)) => {
            tr!("files.convert.suffix-side", size = side)
        }
        Target::StripMetadata => tr!("files.convert.suffix-clean"),
        _ => tr!("files.convert.suffix-converted"),
    }
    .to_string()
}
