use std::fmt::Debug;
use std::sync::LazyLock;

use rikka_assist_steps::unknown;
use rikka_figure::{ShapeKind, TextAlign};
use rikka_keyframe::{Ease, Easing, Family};
use rikka_prompt::listed;
use video_editor_export::{Preset, Target};
use video_editor_project::{
    AnimationPresetKind, Direction, Edge, FadeShape, Interpolation, KeyFit, LoopKind, MarkerColor,
    Placing, Streams, TransitionAlignment, TransitionKind, TransitionKnob,
};

use crate::order::AttributeKind;

use crate::time::Parsed;

pub(crate) struct Names<T: 'static> {
    what: &'static str,
    entries: Vec<(String, T)>,
}

impl<T: Copy + PartialEq + Debug> Names<T> {
    fn of(what: &'static str, all: &[T]) -> Names<T> {
        Names {
            what,
            entries: all
                .iter()
                .map(|value| (snake(&format!("{value:?}")), *value))
                .collect(),
        }
    }

    fn with(what: &'static str, entries: &[(&str, T)]) -> Names<T> {
        Names {
            what,
            entries: entries
                .iter()
                .map(|(name, value)| ((*name).to_owned(), *value))
                .collect(),
        }
    }

    pub(crate) fn find(&self, name: &str) -> Parsed<T> {
        self.entries
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| *value)
            .ok_or_else(|| unknown(self.what, name, self.names()))
    }

    #[must_use]
    pub(crate) fn name(&self, value: T) -> &str {
        self.entries
            .iter()
            .find(|(_, known)| *known == value)
            .map_or("", |(name, _)| name.as_str())
    }

    #[must_use]
    pub(crate) fn names(&self) -> Vec<&str> {
        self.entries.iter().map(|(name, _)| name.as_str()).collect()
    }

    #[must_use]
    pub(crate) fn listed(&self) -> String {
        listed(self.names())
    }
}

fn snake(camel: &str) -> String {
    let mut snake = String::with_capacity(camel.len() + 4);
    for (index, character) in camel.chars().enumerate() {
        if character.is_ascii_uppercase() {
            if index > 0 {
                snake.push('_');
            }
            snake.push(character.to_ascii_lowercase());
        } else {
            snake.push(character);
        }
    }
    snake
}

pub(crate) static TRANSITIONS: LazyLock<Names<TransitionKind>> =
    LazyLock::new(|| Names::of("transition", &TransitionKind::ALL));
pub(crate) static ALIGNMENTS: LazyLock<Names<TransitionAlignment>> =
    LazyLock::new(|| Names::of("alignment", &TransitionAlignment::ALL));
pub(crate) static DIRECTIONS: LazyLock<Names<Direction>> =
    LazyLock::new(|| Names::of("direction", &Direction::ALL));
pub(crate) static ANIMATIONS: LazyLock<Names<AnimationPresetKind>> =
    LazyLock::new(|| Names::of("animation", &AnimationPresetKind::ALL));
pub(crate) static LOOPS: LazyLock<Names<LoopKind>> =
    LazyLock::new(|| Names::of("loop", &LoopKind::ALL));
pub(crate) static MARKER_COLORS: LazyLock<Names<MarkerColor>> =
    LazyLock::new(|| Names::of("marker color", &MarkerColor::ALL));
pub(crate) static FADE_SHAPES: LazyLock<Names<FadeShape>> =
    LazyLock::new(|| Names::of("fade shape", &FadeShape::ALL));
pub(crate) static SHAPES: LazyLock<Names<ShapeKind>> =
    LazyLock::new(|| Names::of("shape", &ShapeKind::ALL));
pub(crate) static ALIGNS: LazyLock<Names<TextAlign>> =
    LazyLock::new(|| Names::of("alignment", &TextAlign::ALL));
pub(crate) static STREAMS: LazyLock<Names<Streams>> = LazyLock::new(|| {
    Names::with(
        "stream choice",
        &[
            ("both", Streams::Both),
            ("picture", Streams::Picture),
            ("sound", Streams::Sound),
        ],
    )
});
pub(crate) static PLACINGS: LazyLock<Names<Placing>> = LazyLock::new(|| {
    Names::with(
        "placing",
        &[
            ("overwrite", Placing::Overwrite),
            ("insert", Placing::Insert),
        ],
    )
});
pub(crate) static KNOBS: LazyLock<Names<TransitionKnob>> = LazyLock::new(|| {
    Names::with(
        "transition setting",
        &[
            ("amount", TransitionKnob::Amount),
            ("softness", TransitionKnob::Softness),
            ("blur", TransitionKnob::Blur),
            ("size", TransitionKnob::Size),
            ("shutter", TransitionKnob::Shutter),
            ("tint", TransitionKnob::Tint),
        ],
    )
});
pub(crate) static ATTRIBUTES: LazyLock<Names<AttributeKind>> = LazyLock::new(|| {
    Names::of(
        "attribute",
        &[
            AttributeKind::Placement,
            AttributeKind::Picture,
            AttributeKind::Speed,
            AttributeKind::AnimationPresets,
            AttributeKind::Effects,
            AttributeKind::Sound,
            AttributeKind::Camera,
        ],
    )
});
pub(crate) static KEY_FITS: LazyLock<Names<KeyFit>> =
    LazyLock::new(|| Names::of("key fit", &[KeyFit::Maintain, KeyFit::Stretch]));
pub(crate) static EDGES: LazyLock<Names<Edge>> =
    LazyLock::new(|| Names::with("edge", &[("head", Edge::Head), ("tail", Edge::Tail)]));
pub(crate) static TARGETS: LazyLock<Names<Target>> =
    LazyLock::new(|| Names::of("export target", &Target::ALL));
pub(crate) static QUALITIES: LazyLock<Names<Preset>> =
    LazyLock::new(|| Names::of("export preset", &Preset::ALL));

pub(crate) static EASINGS: LazyLock<Names<Easing>> = LazyLock::new(|| {
    let mut entries = vec![("linear".to_owned(), Easing::LINEAR)];
    for family in Family::ALL
        .into_iter()
        .filter(|family| *family != Family::Linear)
    {
        for ease in Ease::ALL {
            entries.push((
                format!(
                    "{}_{}",
                    snake(&format!("{family:?}")),
                    snake(&format!("{ease:?}"))
                ),
                Easing::new(family, ease),
            ));
        }
    }
    Names {
        what: "easing",
        entries,
    }
});

pub(crate) static INTERPOLATIONS: LazyLock<Names<Interpolation>> = LazyLock::new(|| {
    let mut entries: Vec<(String, Interpolation)> = [
        ("linear", Interpolation::Linear),
        ("hold", Interpolation::Hold),
        ("ease", Interpolation::EasyEase),
        ("ease_in", Interpolation::EasyEaseIn),
        ("ease_out", Interpolation::EasyEaseOut),
        ("auto", Interpolation::Auto),
        ("continuous", Interpolation::Continuous),
    ]
    .into_iter()
    .map(|(name, interpolation)| (name.to_owned(), interpolation))
    .collect();
    entries.extend(
        EASINGS
            .entries
            .iter()
            .skip(1)
            .map(|(name, easing)| (name.clone(), Interpolation::Preset(*easing))),
    );
    Names {
        what: "interpolation",
        entries,
    }
});
