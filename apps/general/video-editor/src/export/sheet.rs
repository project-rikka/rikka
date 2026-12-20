use rikka_app::prelude::*;
use rikka_video::SoundFormat;
use rikka_widgets::{column, row};
use video_editor_export::{Plan, Preset, Settings, StillFormat, Target};
use video_editor_project::{Format, Timecode};

use super::Exporting;
use super::details;
use super::wording;
use crate::editor::VideoEditor;
use crate::view::STAGE;

const WIDTH: f32 = 540.0;
const GLYPH: f32 = 18.0;

pub(crate) fn sheet(editor: &VideoEditor, exporting: &Exporting) -> Vec<Element> {
    let project = editor.project();
    let format = project.format();
    let settings = *exporting.settings();
    let ready = exporting.is_ready(project);
    let target = Target::ALL
        .iter()
        .position(|candidate| *candidate == settings.target)
        .unwrap_or(0);
    let facts = facts(editor, exporting);
    let body = column! {
        segmented(target)
            .segments(Target::ALL.map(wording::target))
            .on_select(|editor: &mut VideoEditor, selected: usize| {
                editor.tune_export(|settings| settings.target = Target::ALL[selected]);
            })
            .fill_width();
        motion::swap(target, flavour(&settings, format));
        motion::swap(facts.clone(), text(facts).caption().muted().fill_width());
        column! {
            location(exporting);
            collapsible(warnings(editor, exporting)).fill_width();
        }
        .fill_width();
        unfold(exporting.details());
        collapsible(exporting.details().then(|| details::rows(editor, exporting)));
    }
    .gap(Space::ROOMY)
    .fill_width();
    dialog(tr!("video-editor.export.title"), body)
        .cancel(
            tr!("video-editor.export.cancel"),
            VideoEditor::close_export_sheet,
        )
        .accept(tr!("video-editor.export.export"), VideoEditor::export)
        .ready(ready)
        .width(WIDTH)
        .keyed(("video-editor-export", exporting.key()))
        .centered_on(STAGE)
        .with_scrim()
}

fn flavour(settings: &Settings, format: Format) -> Element {
    match settings.target {
        Target::Video => {
            let selected = settings.video.preset(format);
            let mut labels: Vec<Label> = Preset::ALL.map(wording::preset).into();
            if selected.is_none() {
                labels.push(tr!("video-editor.export.custom"));
            }
            let selected = selected
                .and_then(|preset| {
                    Preset::ALL
                        .iter()
                        .position(|candidate| *candidate == preset)
                })
                .unwrap_or(Preset::ALL.len());
            segmented(selected)
                .segments(labels)
                .on_select(move |editor: &mut VideoEditor, selected: usize| {
                    if let Some(preset) = Preset::ALL.get(selected).copied() {
                        editor.tune_export(|settings| {
                            settings.video = settings.video.with_preset(preset, format);
                        });
                    }
                })
                .fill_width()
                .build()
        }
        Target::Audio => segmented(
            SoundFormat::ALL
                .iter()
                .position(|candidate| *candidate == settings.audio.codec)
                .unwrap_or(0),
        )
        .segments(SoundFormat::ALL.map(wording::sound_codec))
        .on_select(|editor: &mut VideoEditor, selected: usize| {
            editor.tune_export(|settings| settings.audio.codec = SoundFormat::ALL[selected]);
        })
        .fill_width()
        .build(),
        Target::Still => segmented(
            StillFormat::ALL
                .iter()
                .position(|candidate| *candidate == settings.still.format)
                .unwrap_or(0),
        )
        .segments(StillFormat::ALL.map(wording::still_format))
        .on_select(|editor: &mut VideoEditor, selected: usize| {
            editor.tune_export(|settings| settings.still.format = StillFormat::ALL[selected]);
        })
        .fill_width()
        .build(),
    }
}

fn facts(editor: &VideoEditor, exporting: &Exporting) -> String {
    let project = editor.project();
    let format = project.format();
    let settings = exporting.settings();
    let length = |output| {
        exporting.span(project).map_or_else(
            || tr!("video-editor.export.nothing"),
            |span| {
                let plan = Plan::new(span, format.rate, output);
                Label::from(rikka_format::format_duration(plan.duration()))
            },
        )
    };
    let facts = match settings.target {
        Target::Video => {
            let video = &settings.video;
            let rate = video.frame_rate.rate(format.rate);
            vec![
                Label::from(wording::size(video.resolution.size(format))),
                Label::from(wording::rate(rate)),
                wording::codec(video.codec),
                wording::range(exporting.range()),
                length(rate),
            ]
        }
        Target::Audio => {
            let audio = &settings.audio;
            let quality = match audio.codec {
                SoundFormat::Wav => wording::depth(audio.depth),
                SoundFormat::Aac => Label::from(wording::kilobits(audio.bitrate)),
            };
            vec![
                Label::from(wording::sample_rate(audio.sample_rate)),
                quality,
                wording::range(exporting.range()),
                length(format.rate),
            ]
        }
        Target::Still => vec![
            Label::from(wording::size(settings.still.resolution.size(format))),
            tr!(
                "video-editor.export.at",
                timecode = Timecode::from_frame(exporting.frame(), format.rate)
                    .to_string()
                    .as_str()
            ),
        ],
    };
    wording::joined(&facts)
}

fn location(exporting: &Exporting) -> impl View {
    let path = exporting.path();
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let folder = exporting.folder().display().to_string();
    row! {
        icon(MaterialSymbol::FOLDER)
            .extent(Length::px(GLYPH))
            .color(palette().text_muted);
        column! {
            text(name).semibold().no_wrap();
            text(folder).caption().muted().no_wrap();
        }
        .gap(Space::NONE)
        .grow(1.0)
        .shrink(1.0);
        button(text(tr!("video-editor.export.change")))
            .small()
            .enabled(!exporting.is_asking())
            .loading(exporting.is_asking())
            .on_press(VideoEditor::select_export_location);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}

fn warnings(editor: &VideoEditor, exporting: &Exporting) -> Option<Element> {
    let settings = exporting.settings();
    let missing = editor.offline().len();
    let warning = if let Some(trouble) = exporting.trouble() {
        trouble.clone()
    } else if settings.target != Target::Still && exporting.span(editor.project()).is_none() {
        tr!("video-editor.export.empty_range")
    } else if settings.target == Target::Audio && !editor.project().is_audible() {
        tr!("video-editor.export.silent")
    } else if missing > 0 && settings.target != Target::Audio {
        tr!("video-editor.export.offline", count = missing)
    } else {
        return None;
    };
    Some(
        container(motion::swap(
            warning.to_string(),
            text(warning).caption().color(palette().danger).fill_width(),
        ))
        .padding(Inset::edges(
            Space::ROOMY,
            Space::NONE,
            Space::NONE,
            Space::NONE,
        ))
        .fill_width()
        .build(),
    )
}

fn unfold(open: bool) -> impl View {
    container(
        row! {
            twistie(open, GLYPH, palette().text_muted);
            text(tr!("video-editor.export.details")).muted();
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .on_press(VideoEditor::toggle_export_details)
    .focusless()
    .fill_width()
}
