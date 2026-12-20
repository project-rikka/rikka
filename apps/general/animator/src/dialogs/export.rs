use animator_export::{
    EYE_DISTANCES, Encoding, FRAME_RATES, PROJECTIONS, Plan, Projection, QUALITIES, SOUND_BITRATES,
    TARGETS, Target, WAV_DEPTHS, mix_layout, position,
};
use animator_panorama::Panorama;
use animator_transport::MixLayout;
use rikka_app::prelude::*;
use rikka_video::{Container, EncodeSpeed, EncoderChoice, RateMode, SoundFormat, VideoCodec};
use rikka_widgets::{column, column_of, row};

use super::size::{self, Purpose};
use super::{STAGE, labelled};
use crate::animator::Animator;
use crate::output::{Exporting, frame};

const WIDTH: f32 = 720.0;
const FRAME_DIGITS: usize = 6;
const BITRATE_DIGITS: usize = 3;
const READOUT_WIDTH: f32 = 32.0;

pub(super) fn sheet(exporting: &Exporting, last_frame: u32) -> Element {
    let body = row! {
        container(picture(exporting, last_frame)).width(0.0).grow(1.0);
        container(encoding(exporting)).width(0.0).grow(1.0);
    }
    .gap(Space::LOOSE)
    .align_items(Align::Start)
    .fill_width();
    let title = match exporting.encoding().target {
        Target::Video => tr!("animator.export.title"),
        Target::Audio => tr!("animator.export.choose_sound"),
    };
    dialog(title, body)
        .cancel(tr!("animator.output.cancel"), |animator: &mut Animator| {
            animator.output_mut().close();
        })
        .accept(tr!("animator.export.export"), Animator::export)
        .ready(exporting.can_export())
        .width(WIDTH)
        .keyed(("animator-export-sheet", exporting.key()))
        .centered_on(STAGE)
        .build()
}

fn tune(animator: &mut Animator, change: impl FnOnce(&mut Encoding)) {
    if let Some(exporting) = animator.output_mut().exporting_mut() {
        change(exporting.encoding_mut());
    }
}

fn project(animator: &mut Animator, change: impl FnOnce(&mut Projection)) {
    if let Some(exporting) = animator.output_mut().exporting_mut() {
        change(exporting.projection_mut());
    }
}

fn heading(caption: Label) -> impl View {
    text(caption).caption().semibold()
}

fn picture(exporting: &Exporting, last_frame: u32) -> impl View {
    let encoding = exporting.encoding();
    let rates: Vec<Label> = FRAME_RATES
        .iter()
        .map(|(_, name)| Label::from(format!("{name} fps")))
        .collect();
    let projection = exporting.projection();
    let framing = match projection.panorama {
        None => motion::swap("standard", size::rows(exporting.sizing(), Purpose::Export)),
        Some(panorama) => motion::swap("panorama", panorama_rows(projection, panorama)),
    };
    column! {
        heading(tr!("animator.export.picture"));
        labelled(
            tr!("animator.export.projection"),
            segmented(position(&PROJECTIONS, projection.panorama).unwrap_or(0))
                .segments(PROJECTIONS.iter().map(|(panorama, _)| animator_export::projection_label(*panorama)))
                .control_size(ControlSize::Small)
                .on_select(|animator: &mut Animator, chosen: usize| {
                    motion::reshape();
                    if let Some(exporting) = animator.output_mut().exporting_mut() {
                        exporting.choose_projection(PROJECTIONS[chosen].0);
                    }
                })
                .grow(1.0),
        );
        framing;
        labelled(
            tr!("animator.export.frame_rate"),
            combo(position(&FRAME_RATES, encoding.frame_rate))
                .options(rates)
                .on_select(|animator: &mut Animator, chosen: usize| {
                    tune(animator, |encoding| encoding.frame_rate = FRAME_RATES[chosen].0);
                })
                .grow(1.0),
        );
        labelled(tr!("animator.export.range"), range(exporting, last_frame));
        labelled(tr!("animator.export.length"), length(exporting));
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn panorama_rows(projection: Projection, panorama: Panorama) -> impl View {
    let sizes: Vec<Label> = panorama
        .widths()
        .iter()
        .map(|width| {
            let frame = panorama.frame(*width);
            Label::from(format!("{} × {}", frame.width, frame.height))
        })
        .collect();
    let mut rows: Vec<Element> = vec![
        labelled(
            tr!("animator.output.size"),
            combo(
                panorama
                    .widths()
                    .iter()
                    .position(|width| *width == projection.width),
            )
            .options(sizes)
            .on_select(move |animator: &mut Animator, chosen: usize| {
                project(animator, |projection| {
                    projection.width = panorama.widths()[chosen];
                });
            })
            .grow(1.0),
        )
        .build(),
    ];
    if panorama.is_stereo() {
        rows.push(motion::unfold(
            "eye-distance",
            labelled(
                tr!("animator.export.eye_distance"),
                eye_distance(projection.eye_distance_mm),
            ),
        ));
    }
    column_of(rows).gap(Space::ROOMY).fill_width()
}

fn eye_distance(millimetres: u8) -> impl View {
    row! {
        slider(f32::from(millimetres))
            .range(f32::from(*EYE_DISTANCES.start())..=f32::from(*EYE_DISTANCES.end()))
            .step(1.0)
            .control_size(ControlSize::Small)
            .on_change(|animator: &mut Animator, millimetres: f32| {
                project(animator, |projection| {
                    projection.eye_distance_mm = millimetres.round() as u8;
                });
            })
            .grow(1.0);
        text(format!("{millimetres} mm")).caption().width(READOUT_WIDTH);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .grow(1.0)
}

fn range(exporting: &Exporting, last_frame: u32) -> impl View {
    let valid_range = exporting.range().is_some();
    row! {
        frame_field(exporting.first(), valid_range).grow(1.0);
        text("–").muted();
        frame_field(exporting.last(), valid_range).grow(1.0);
        button(icon(MaterialSymbol::SELECT_ALL).extent(Length::px(18.0)))
            .icon_only()
            .small()
            .ghost()
            .on_press(move |animator: &mut Animator| {
                if let Some(exporting) = animator.output_mut().exporting_mut() {
                    exporting.first().set_text("0");
                    exporting.last().set_text(last_frame.to_string());
                }
            })
            .tooltip(tr!("animator.tip.all_frames"));
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .grow(1.0)
}

fn frame_field(typed: &TextDocument, ordered: bool) -> TextField {
    text_field(typed)
        .max_len(FRAME_DIGITS)
        .error(!ordered || frame(&typed.text()).is_none())
        .on_submit(|animator: &mut Animator| animator.export())
}

fn length(exporting: &Exporting) -> impl View {
    let label = exporting.range().map_or_else(
        || Label::from("—"),
        |(first, last)| {
            let plan = Plan::new(first, last, exporting.encoding().frame_rate);
            tr!(
                "animator.export.frames",
                duration = rikka_format::format_duration(plan.duration()).as_str(),
                frames = plan.frames()
            )
        },
    );
    text(label).caption().grow(1.0)
}

fn encoding(exporting: &Exporting) -> impl View {
    let encoding = exporting.encoding();
    let rows = match encoding.target {
        Target::Video => motion::swap("video", video(exporting)),
        Target::Audio => motion::swap("audio", audio(encoding)),
    };
    column! {
        heading(tr!("animator.export.encoding"));
        labelled(
            tr!("animator.export.target"),
            segmented(position(&TARGETS, encoding.target).unwrap_or(0))
                .segments(TARGETS.iter().map(|(target, _)| animator_export::target_label(*target)))
                .control_size(ControlSize::Small)
                .on_select(|animator: &mut Animator, chosen: usize| {
                    motion::reshape();
                    tune(animator, |encoding| encoding.target = TARGETS[chosen].0);
                })
                .grow(1.0),
        );
        rows;
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn audio(encoding: &Encoding) -> impl View {
    let detail = match encoding.sound_format {
        SoundFormat::Wav => motion::swap(
            "depth",
            labelled(
                tr!("animator.export.depth"),
                segmented(position(&WAV_DEPTHS, encoding.wav_depth).unwrap_or(0))
                    .segments(
                        WAV_DEPTHS
                            .iter()
                            .map(|(depth, _)| animator_export::depth_label(*depth)),
                    )
                    .control_size(ControlSize::Small)
                    .on_select(|animator: &mut Animator, chosen: usize| {
                        tune(animator, |encoding| {
                            encoding.wav_depth = WAV_DEPTHS[chosen].0
                        });
                    })
                    .grow(1.0),
            ),
        ),
        SoundFormat::Aac => motion::swap(
            "bitrate",
            labelled(
                tr!("animator.export.bitrate"),
                sound_bitrate(encoding, MixLayout::Stereo, true),
            ),
        ),
    };
    column! {
        labelled(
            tr!("animator.export.format"),
            segmented(index_of(&SoundFormat::ALL, encoding.sound_format).unwrap_or(0))
                .segments(SoundFormat::ALL.map(animator_export::sound_format_label))
                .control_size(ControlSize::Small)
                .on_select(|animator: &mut Animator, chosen: usize| {
                    tune(animator, |encoding| encoding.sound_format = SoundFormat::ALL[chosen]);
                })
                .grow(1.0),
        );
        detail;
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn containers(spherical: bool) -> Vec<Container> {
    Container::ALL
        .into_iter()
        .filter(|container| !spherical || container.holds_spherical())
        .collect()
}

fn video(exporting: &Exporting) -> impl View {
    let encoding = exporting.encoding();
    let spherical = exporting.projection().panorama.is_some();
    let amount = match encoding.rate {
        RateMode::Quality => motion::swap(
            "quality",
            labelled(tr!("animator.export.quality"), quality(encoding.quality)),
        ),
        RateMode::Bitrate => motion::swap(
            "bitrate",
            labelled(tr!("animator.export.bitrate"), bitrate(exporting)),
        ),
    };
    column! {
        labelled(
            tr!("animator.export.format"),
            choices(&containers(spherical), encoding.container, animator_export::container_label)
                .on_select(move |animator: &mut Animator, chosen: usize| {
                    tune(animator, |encoding| encoding.container = containers(spherical)[chosen]);
                })
                .grow(1.0),
        );
        labelled(
            tr!("animator.export.codec"),
            segmented(index_of(&VideoCodec::EXPORTED, encoding.codec).unwrap_or(0))
                .segments(VideoCodec::EXPORTED.map(animator_export::codec_label))
                .control_size(ControlSize::Small)
                .on_select(|animator: &mut Animator, chosen: usize| {
                    tune(animator, |encoding| encoding.codec = VideoCodec::EXPORTED[chosen]);
                })
                .grow(1.0),
        );
        labelled(
            tr!("animator.export.encoder"),
            choices(&EncoderChoice::EXPORTED, encoding.encoder, animator_export::encoder_label)
                .on_select(|animator: &mut Animator, chosen: usize| {
                    tune(animator, |encoding| encoding.encoder = EncoderChoice::EXPORTED[chosen]);
                })
                .grow(1.0),
        );
        labelled(
            tr!("animator.export.speed"),
            choices(&EncodeSpeed::ALL, encoding.speed, animator_export::speed_label)
                .on_select(|animator: &mut Animator, chosen: usize| {
                    tune(animator, |encoding| encoding.speed = EncodeSpeed::ALL[chosen]);
                })
                .grow(1.0),
        );
        labelled(
            tr!("animator.export.rate"),
            segmented(index_of(&RateMode::ALL, encoding.rate).unwrap_or(0))
                .segments(RateMode::ALL.map(animator_export::rate_label))
                .control_size(ControlSize::Small)
                .on_select(|animator: &mut Animator, chosen: usize| {
                    tune(animator, |encoding| encoding.rate = RateMode::ALL[chosen]);
                })
                .grow(1.0),
        );
        amount;
        labelled(tr!("animator.export.sound"), sound(exporting));
    }
    .gap(Space::ROOMY)
    .fill_width()
}

fn index_of<T: PartialEq>(values: &[T], value: T) -> Option<usize> {
    values.iter().position(|candidate| *candidate == value)
}

fn choices<T: Copy + PartialEq>(values: &[T], chosen: T, label: impl Fn(T) -> Label) -> Combo {
    combo(index_of(values, chosen)).options(values.iter().map(|value| label(*value)))
}

fn quality(level: u8) -> impl View {
    row! {
        slider(f32::from(level))
            .range(f32::from(*QUALITIES.start())..=f32::from(*QUALITIES.end()))
            .step(1.0)
            .control_size(ControlSize::Small)
            .on_change(|animator: &mut Animator, level: f32| {
                tune(animator, |encoding| encoding.quality = level.round() as u8);
            })
            .grow(1.0);
        text(level.to_string()).caption().width(READOUT_WIDTH);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .grow(1.0)
}

fn bitrate(exporting: &Exporting) -> impl View {
    row! {
        text_field(exporting.bitrate())
            .max_len(BITRATE_DIGITS)
            .error(exporting.typed_bitrate().is_none())
            .on_submit(|animator: &mut Animator| animator.export())
            .grow(1.0);
        text("Mbit/s").caption().muted();
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .grow(1.0)
}

fn sound(exporting: &Exporting) -> impl View {
    let encoding = exporting.encoding();
    let has_sound = exporting.has_sound();
    row! {
        switch(has_sound && encoding.sound)
            .control_size(ControlSize::Small)
            .enabled(has_sound)
            .on_toggle(|animator: &mut Animator, on: bool| tune(animator, |encoding| encoding.sound = on));
        sound_bitrate(
            encoding,
            mix_layout(exporting.projection().panorama.is_some()),
            has_sound && encoding.sound,
        );
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .grow(1.0)
}

fn sound_bitrate(encoding: &Encoding, layout: MixLayout, enabled: bool) -> Combo {
    combo(
        SOUND_BITRATES
            .iter()
            .position(|bitrate| *bitrate == encoding.sound_bitrate),
    )
    .options(SOUND_BITRATES.map(|bitrate| animator_export::sound_bitrate_label(layout, bitrate)))
    .enabled(enabled)
    .on_select(|animator: &mut Animator, chosen: usize| {
        tune(animator, |encoding| {
            encoding.sound_bitrate = SOUND_BITRATES[chosen]
        });
    })
    .grow(1.0)
}
