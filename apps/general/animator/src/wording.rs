use std::error::Error;
use std::path::Path;

use animator_cast::{Cast, Prop, Subject};
use animator_document::FileKind;
use animator_fluid::EmitterId;
use animator_motion::Mode;
use animator_prop::{BuiltinModel, PropKind};
use animator_stage::StageError;
use rikka_format::{format_bytes, group_digits};
use rikka_i18n::tr;
use rikka_model::{Error as ModelError, Limit};
use rikka_ui::Label;

use crate::animator::{DockTab, Picking};
use crate::arrival::{ReadError, Rejection};

pub(crate) fn rejection(file: &str, rejection: &Rejection) -> Label {
    match rejection {
        Rejection::Unreadable(ReadError::Import(error)) => {
            model_refusal(file, error).unwrap_or_else(|| unreadable(file, error))
        }
        Rejection::Unreadable(error) => unreadable(file, error),
        Rejection::Unsupported => tr!("animator.refused.unsupported", file = file),
        Rejection::NoMotion => tr!("animator.refused.no_motion", file = file),
        Rejection::NoModel => tr!("animator.refused.no_model", file = file),
        Rejection::NeedsFigure => tr!("animator.refused.needs_figure", file = file),
        Rejection::NeedsCamera => tr!("animator.refused.needs_camera", file = file),
        Rejection::NeedsStage => tr!("animator.refused.needs_stage", file = file),
        Rejection::NeedsItem => tr!("animator.refused.needs_item", file = file),
        Rejection::NoSkeleton => tr!("animator.refused.no_skeleton", file = file),
        Rejection::BodyMismatch => tr!("animator.refused.body_mismatch", file = file),
        Rejection::Unmatched => tr!("animator.refused.unmatched", file = file),
    }
}

fn unreadable(file: &str, error: &dyn Error) -> Label {
    tr!(
        "animator.refused.unreadable",
        file = file,
        reason = cause(error).as_str()
    )
}

fn model_refusal(file: &str, error: &ModelError) -> Option<Label> {
    match error {
        ModelError::UnsupportedVersion { format, version } => Some(tr!(
            "animator.refused.unsupported_version",
            file = file,
            format = *format,
            version = version.as_str(),
        )),
        ModelError::RequiredExtensions(extensions) => Some(tr!(
            "animator.refused.required_extensions",
            file = file,
            extensions = extensions.join(", ").as_str(),
        )),
        ModelError::LimitsExceeded {
            limit,
            actual,
            allowed,
        } => Some(limit_exceeded(file, *limit, *actual, *allowed)),
        _ => None,
    }
}

fn limit_exceeded(file: &str, limit: Limit, actual: u64, allowed: u64) -> Label {
    let amount = |value: u64| match limit {
        Limit::FileBytes | Limit::ResourceBytes | Limit::TotalBytes => format_bytes(value),
        Limit::Vertices | Limit::Indices | Limit::Keyframes => group_digits(&value.to_string()),
    };
    let (actual, allowed) = (amount(actual), amount(allowed));
    let (actual, allowed) = (actual.as_str(), allowed.as_str());
    let key = match limit {
        Limit::FileBytes => "animator.refused.limit.file_bytes",
        Limit::ResourceBytes => "animator.refused.limit.resource_bytes",
        Limit::TotalBytes => "animator.refused.limit.total_bytes",
        Limit::Vertices => "animator.refused.limit.vertices",
        Limit::Indices => "animator.refused.limit.indices",
        Limit::Keyframes => "animator.refused.limit.keyframes",
    };
    tr!(key, file = file, actual = actual, allowed = allowed)
}

pub(crate) fn body_fit(file: &str, error: &dyn Error) -> Label {
    tr!(
        "animator.refused.body_fit",
        file = file,
        reason = cause(error).as_str()
    )
}

fn cause(error: &dyn Error) -> String {
    error
        .source()
        .map_or_else(|| error.to_string(), animator_ui::error_chain)
}

pub(crate) fn error(error: &StageError) -> Label {
    let reason = cause(error);
    let reason = reason.as_str();
    match error {
        StageError::Upload(_) | StageError::Drawing(_) | StageError::Readback => {
            tr!("animator.refused.drawing", reason = reason)
        }
        StageError::Liquid(_) => tr!("animator.refused.liquid", reason = reason),
        StageError::Physics(_) => tr!("animator.refused.physics", reason = reason),
        StageError::Look(reason) => tr!("animator.refused.look", reason = reason.as_str()),
        StageError::Picker(_) => tr!("animator.refused.picker", reason = reason),
    }
}

pub(crate) fn nothing_picked() -> Label {
    tr!("animator.refused.nothing_picked")
}

pub(crate) fn no_material() -> Label {
    tr!("animator.refused.no_material")
}

pub(crate) fn no_hand(figure: &str) -> Label {
    tr!("animator.refused.no_hand", figure = figure)
}

pub(crate) fn reforming(mode: Mode) -> Label {
    match mode {
        Mode::Easy => tr!("animator.reform.easy"),
        Mode::Detail => tr!("animator.reform.detail"),
    }
}

pub(crate) fn physics(on: bool) -> Label {
    match on {
        false => tr!("animator.command.physics_off"),
        true => tr!("animator.command.physics_on"),
    }
}

pub(crate) fn cut(picking: Picking) -> Label {
    match picking {
        Picking::Keys => tr!("animator.command.cut"),
        Picking::Clips => tr!("animator.command.cut_clips"),
    }
}

pub(crate) fn copy(picking: Picking) -> Label {
    match picking {
        Picking::Keys => tr!("animator.command.copy"),
        Picking::Clips => tr!("animator.command.copy_clips"),
    }
}

pub(crate) fn paste(picking: Picking) -> Label {
    match picking {
        Picking::Keys => tr!("animator.command.paste"),
        Picking::Clips => tr!("animator.command.paste_clips"),
    }
}

pub(crate) fn delete(picking: Picking) -> Label {
    match picking {
        Picking::Keys => tr!("animator.command.delete_keys"),
        Picking::Clips => tr!("animator.command.delete_clips"),
    }
}

pub(crate) fn liquid_name(id: EmitterId) -> String {
    tr!("animator.liquid.named", number = id.0 + 1).to_string()
}

pub(crate) fn subject(cast: &Cast, subject: Subject) -> Label {
    match subject {
        Subject::Figure(id) => cast
            .figure(id)
            .map_or_else(Label::default, |figure| Label::from(figure.name.as_str())),
        Subject::Emitter(id) => cast
            .emitter(id)
            .map_or_else(Label::default, |emitter| Label::from(emitter.name.as_str())),
        Subject::Camera => tr!("animator.subject.camera"),
        Subject::Look => tr!("animator.subject.look"),
        Subject::Wind => tr!("animator.subject.wind"),
        Subject::Sound(id) => cast
            .sound_track(id)
            .map_or_else(Label::default, |track| Label::from(track.name())),
        Subject::Stage | Subject::Item(_) => cast
            .prop(subject)
            .map_or_else(Label::default, |track| prop_subject(&track.prop)),
    }
}

pub(crate) fn unused_dropped(count: usize) -> Label {
    tr!("animator.mmd.notice.unused_dropped", count = count as i64)
}

pub(crate) fn blinks_added(count: usize) -> Label {
    tr!("animator.mmd.notice.blinks_added", count = count as i64)
}

pub(crate) fn pose_unreadable(path: &Path, reason: &str) -> Label {
    tr!(
        "animator.mmd.pose.unreadable",
        file = rikka_format::display_file_name(path).as_str(),
        reason = reason
    )
}

pub(crate) fn pose_unwritable(path: &Path, reason: &str) -> Label {
    tr!(
        "animator.mmd.pose.unwritable",
        file = rikka_format::display_file_name(path).as_str(),
        reason = reason
    )
}

pub(crate) fn no_blink() -> Label {
    tr!("animator.mmd.notice.no_blink")
}

pub(crate) fn prop_subject(prop: &Prop) -> Label {
    let name = prop.name.as_str();
    match (prop.kind, prop.builtin_model()) {
        (PropKind::Stage, _) => tr!("animator.subject.stage", name = name),
        (PropKind::Accessory, Some(BuiltinModel::Board(_))) => {
            tr!("animator.subject.board", name = name)
        }
        (PropKind::Accessory, None) if prop.garment_source().is_some() => {
            tr!("animator.subject.garment", name = name)
        }
        (PropKind::Accessory, None) => tr!("animator.subject.accessory", name = name),
        (PropKind::Camera, _) => tr!("animator.subject.camera_item", name = name),
    }
}

pub(crate) fn item_name_taken(name: &str) -> Label {
    tr!("animator.refused.item_name_taken", name = name)
}

pub(crate) fn holder_refused(error: &animator_prop::Error) -> Label {
    match error {
        animator_prop::Error::Cycle { item, holder } => tr!(
            "animator.refused.holder_cycle",
            item = item.as_str(),
            holder = holder.as_str()
        ),
        other => Label::from(other.to_string()),
    }
}

pub(crate) fn camera_name() -> String {
    tr!("animator.item.camera").to_string()
}

pub(crate) fn board_name() -> String {
    tr!("animator.item.board").to_string()
}

pub(crate) fn screen_name() -> String {
    tr!("animator.item.screen").to_string()
}

pub(crate) fn mirror_name() -> String {
    tr!("animator.item.mirror").to_string()
}

pub(crate) fn device_camera_name(item: &str) -> String {
    tr!("animator.item.device_camera", item = item).to_string()
}

pub(crate) fn garment_name(
    figure: &str,
    slot: animator_wardrobe::Slot,
    origin: animator_garment::Origin,
) -> String {
    let part = animator_ui::slot_label(slot);
    let part = part.as_str();
    match origin {
        animator_garment::Origin::TakenOff => {
            tr!("animator.item.garment", figure = figure, part = part)
        }
        animator_garment::Origin::Copied => {
            tr!("animator.item.garment_copy", figure = figure, part = part)
        }
    }
    .to_string()
}

pub(crate) fn copy_name(name: &str) -> String {
    tr!("animator.liquid.copy", name = name).to_string()
}

pub(crate) fn track_name(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

pub(crate) fn fresh_track_name(tracks: usize) -> String {
    let number = (tracks + 1).to_string();
    tr!("animator.sound.track_name", number = number.as_str()).to_string()
}

pub(crate) fn dock_tab(tab: DockTab) -> Label {
    match tab {
        DockTab::Timeline => tr!("animator.dock.timeline"),
        DockTab::Nodes => tr!("animator.dock.nodes"),
        DockTab::Sound => tr!("animator.dock.sound"),
    }
}

pub(crate) fn split_dock(tab: DockTab) -> Label {
    match tab {
        DockTab::Sound => tr!("animator.command.stack_dock"),
        DockTab::Timeline | DockTab::Nodes => tr!("animator.command.split_dock"),
    }
}

pub(crate) fn file_kind(kind: FileKind) -> Label {
    match kind {
        FileKind::Model => tr!("animator.relink.kind_model"),
        FileKind::Prop => tr!("animator.relink.kind_prop"),
        FileKind::Sound => tr!("animator.relink.kind_sound"),
        FileKind::LookAsset => tr!("animator.relink.kind_look"),
        FileKind::Video => tr!("animator.relink.kind_video"),
    }
}
