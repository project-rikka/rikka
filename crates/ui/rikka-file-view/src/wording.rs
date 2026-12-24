use std::time::Duration;

use rikka_format::{format_bytes, format_duration, group_digits};
use rikka_i18n::tr;
use rikka_model::mmd::Vmd;
use rikka_model::{Error, Limit, Model};
use rikka_types::saturating_seconds;
use rikka_ui::Label;

/// Says that a file could not be read, with every cause of `error`.
#[must_use]
pub fn unreadable(error: &dyn std::error::Error) -> Label {
    let mut reason = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        reason = format!("{reason}: {cause}");
        source = cause.source();
    }
    tr!("file-view.unreadable", reason = reason.as_str())
}

pub(crate) fn too_large(width: u32, height: u32) -> Label {
    tr!("file-view.too-large", width = width, height = height)
}

pub(crate) fn figure(model: &Model) -> Label {
    tr!(
        "file-view.figure.detail",
        triangles = model.triangle_count(),
        materials = model.materials.len(),
    )
}

pub(crate) fn motion(motion: &Model) -> Label {
    let vmd = motion.extensions.get::<Vmd>();
    let nameless = tr!("file-view.figure.nameless");
    let model_name = vmd
        .map(|vmd| vmd.model.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or(&nameless);
    let keyframes = vmd.map_or(0, |vmd| vmd.bones.len() + vmd.morphs.len());
    let length = format_duration(
        motion
            .animations
            .first()
            .map_or(Duration::ZERO, |animation| {
                saturating_seconds(animation.duration())
            }),
    );

    tr!(
        "file-view.figure.motion",
        model = model_name,
        keyframes = keyframes,
        length = &length,
    )
}

pub(crate) fn model_refusal(error: &Error) -> Option<Label> {
    match error {
        Error::UnsupportedVersion { format, version } => Some(tr!(
            "file-view.figure.unsupported_version",
            format = *format,
            version = version.as_str(),
        )),
        Error::RequiredExtensions(extensions) => Some(tr!(
            "file-view.figure.required_extensions",
            extensions = extensions.join(", ").as_str(),
        )),
        Error::LimitsExceeded {
            limit,
            actual,
            allowed,
        } => Some(limit_exceeded(*limit, *actual, *allowed)),
        _ => None,
    }
}

fn limit_exceeded(limit: Limit, actual: u64, allowed: u64) -> Label {
    let amount = |value: u64| match limit {
        Limit::FileBytes | Limit::ResourceBytes | Limit::TotalBytes => format_bytes(value),
        Limit::Vertices | Limit::Indices | Limit::Keyframes => group_digits(&value.to_string()),
    };
    let (actual, allowed) = (amount(actual), amount(allowed));
    let (actual, allowed) = (actual.as_str(), allowed.as_str());
    match limit {
        Limit::FileBytes => tr!(
            "file-view.figure.limit.file_bytes",
            actual = actual,
            allowed = allowed
        ),
        Limit::ResourceBytes => tr!(
            "file-view.figure.limit.resource_bytes",
            actual = actual,
            allowed = allowed
        ),
        Limit::TotalBytes => tr!(
            "file-view.figure.limit.total_bytes",
            actual = actual,
            allowed = allowed
        ),
        Limit::Vertices => tr!(
            "file-view.figure.limit.vertices",
            actual = actual,
            allowed = allowed
        ),
        Limit::Indices => tr!(
            "file-view.figure.limit.indices",
            actual = actual,
            allowed = allowed
        ),
        Limit::Keyframes => tr!(
            "file-view.figure.limit.keyframes",
            actual = actual,
            allowed = allowed
        ),
    }
}
