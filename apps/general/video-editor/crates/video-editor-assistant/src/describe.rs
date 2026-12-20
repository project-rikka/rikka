use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::time::Duration;

use rikka_prompt::number;
use video_editor_analysis::{Hearing, Shots};
use video_editor_project::{
    Art, Clip, ClipId, Edge, Media, MediaId, Project, Source, Stream, Value,
};

use crate::order::ListenOrder;
use crate::time::Clock;
use crate::vocabulary::{
    ALIGNS, ANIMATIONS, DIRECTIONS, FADE_SHAPES, LOOPS, MARKER_COLORS, SHAPES, TRANSITIONS,
};

const MOST_LISTED: usize = 200;
const MOST_KEYS: usize = 24;

#[derive(Debug)]
pub struct ProjectView<'a> {
    pub project: &'a Project,
    pub title: &'a str,
    pub saved: bool,
    pub playhead: i64,
    pub selected: &'a BTreeSet<ClipId>,
    pub offline: &'a BTreeSet<MediaId>,
}

fn seconds(clock: &Clock, frames: i64) -> String {
    format!("{} s", number(clock.seconds(frames)))
}

fn percent(value: f32) -> String {
    format!("{}%", number(f64::from(value) * 100.0))
}

fn kind(clip: &Clip) -> String {
    match clip.source() {
        Source::Footage { .. } => "footage".to_owned(),
        Source::Graphic(graphic) => match &graphic.art {
            Art::Text { lettering, .. } => format!("text \"{}\"", short(&lettering.text)),
            Art::Shape { shape, .. } => format!("shape {}", SHAPES.name(shape.kind())),
            Art::Line { arrow, .. } => match arrow {
                true => "arrow".to_owned(),
                false => "line".to_owned(),
            },
        },
        Source::Region(region) => match region.is_whole() {
            true => "whole-frame effect range".to_owned(),
            false => "effect range".to_owned(),
        },
        Source::Camera(_) => "camera".to_owned(),
    }
}

fn short(text: &str) -> String {
    let flat = text.replace('\n', " / ");
    match flat.chars().count() > 60 {
        true => format!("{}…", flat.chars().take(60).collect::<String>()),
        false => flat,
    }
}

fn streams(project: &Project, clip: &Clip) -> &'static str {
    match (
        project.carries(clip, Stream::Picture),
        project.carries(clip, Stream::Sound),
    ) {
        (true, true) => "picture+sound",
        (true, false) => "picture only",
        (false, true) => "sound only",
        (false, false) => "no stream",
    }
}

fn summary(
    project: &Project,
    offsets: &BTreeMap<ClipId, i64>,
    clock: &Clock,
    clip: &Clip,
) -> String {
    let mut line = format!(
        "c{} {} {}–{} ({})",
        clip.id().number(),
        kind(clip),
        clock.timecode(clip.start()),
        clock.timecode(clip.end()),
        seconds(clock, clip.length())
    );
    if let Some(media_id) = clip.media() {
        let name = project.media(media_id).map(Media::name).unwrap_or_default();
        let source_end = clip.source_at(clip.end() - 1) + 1;
        let _ = write!(
            line,
            " · m{} \"{name}\" source {}–{} · {}",
            media_id.number(),
            clock.timecode(clip.source_in()),
            clock.timecode(source_end),
            streams(project, clip)
        );
        if (clip.speed() - 1.0).abs() > 1e-6 {
            let _ = write!(line, " · speed {}", percent(clip.speed() as f32));
        }
        if let Some(treatment) = clip.treatment()
            && project.carries(clip, Stream::Sound)
        {
            let mix = treatment.mix;
            if (mix.volume - 1.0).abs() > 1e-6 {
                let _ = write!(line, " · volume {}", percent(mix.volume));
            }
            if mix.muted {
                line.push_str(" · muted");
            }
        }
    }
    if let Some(link) = clip.link() {
        let _ = write!(line, " · link {}", link.number());
        if let Some(offset) = offsets.get(&clip.id()) {
            let _ = write!(line, " ({offset:+} frames out of sync)");
        }
    }
    if !clip.effects().is_empty() {
        let names: Vec<&str> = clip
            .effects()
            .iter()
            .map(|slot| rikka_assist_effects::name_of(slot.effect.kind()))
            .collect();
        let _ = write!(line, " · effects {}", names.join(", "));
    }
    for (edge, word) in [(Edge::Head, "head"), (Edge::Tail, "tail")] {
        if let Some(transition) = clip.transitions().at(edge) {
            let _ = write!(
                line,
                " · {word} {} {}",
                TRANSITIONS.name(transition.kind),
                seconds(clock, transition.length())
            );
        }
    }
    let keyed: Vec<String> = clip
        .properties()
        .iter()
        .filter(|property| clip.is_keyed(property))
        .map(property_name)
        .collect();
    if !keyed.is_empty() {
        let _ = write!(line, " · keyed {}", keyed.join(", "));
    }
    if clip.tween().is_some() {
        line.push_str(" · motion");
    }
    let presets = clip.animation_presets();
    if let Some(preset) = presets.in_preset {
        let _ = write!(line, " · in {}", ANIMATIONS.name(preset.kind));
    }
    if let Some(preset) = presets.out_preset {
        let _ = write!(line, " · out {}", ANIMATIONS.name(preset.kind));
    }
    if let Some(preset) = presets.loop_preset {
        let _ = write!(line, " · loop {}", LOOPS.name(preset.kind));
    }
    if !clip.markers().is_empty() {
        let _ = write!(line, " · {} marker(s)", clip.markers().len());
    }
    line
}

fn property_name(property: &video_editor_project::Property) -> String {
    match property {
        video_editor_project::Property::Effect { slot, knob } => {
            format!("effect.{}.{knob}", slot + 1)
        }
        field => field.name().unwrap_or_default().to_owned(),
    }
}

#[must_use]
pub fn describe_project(view: &ProjectView<'_>, span: Option<std::ops::Range<i64>>) -> String {
    let project = view.project;
    let clock = Clock::of_project(project, view.playhead);
    let offsets = project.sync_offsets();
    let format = project.format();
    let mut text = format!(
        "Project \"{}\"{} · {}×{} · {} fps{} · length {} ({} frames)\n",
        view.title,
        match view.saved {
            true => "",
            false => " (unsaved changes)",
        },
        format.width,
        format.height,
        number(project.rate().per_second()),
        match project.rate().drops_frames() {
            true => " drop-frame",
            false => "",
        },
        clock.timecode(project.end()),
        project.end()
    );
    let marks = project.marks();
    let _ = writeln!(
        text,
        "Playhead {}. In {}, Out {}. Selected: {}.",
        clock.stamp(view.playhead),
        marks
            .mark_in
            .map_or("none".to_owned(), |at| clock.timecode(at)),
        marks.mark_out.map_or("none".to_owned(), |at| format!(
            "{} (last frame)",
            clock.timecode(at)
        )),
        match view.selected.is_empty() {
            true => "nothing".to_owned(),
            false => view
                .selected
                .iter()
                .map(|id| format!("c{}", id.number()))
                .collect::<Vec<String>>()
                .join(", "),
        }
    );
    if let Some(span) = &span {
        let _ = writeln!(
            text,
            "Showing clips that overlap {}–{}.",
            clock.timecode(span.start),
            clock.timecode(span.end)
        );
    }
    text.push_str(
        "Layers (layer 0 draws at the back and is the top row; higher layers draw in front):\n",
    );
    let mut listed = 0;
    for (index, layer) in project.layers().iter().enumerate() {
        let clips: Vec<&Clip> = layer
            .clips()
            .iter()
            .filter(|clip| {
                span.as_ref()
                    .is_none_or(|span| clip.start() < span.end && span.start < clip.end())
            })
            .map(|clip| &**clip)
            .collect();
        if clips.is_empty() && layer.is_shown() && !layer.is_locked() {
            continue;
        }
        let _ = writeln!(
            text,
            "layer {index}{}{}:{}",
            match layer.is_shown() {
                true => "",
                false => " (hidden)",
            },
            match layer.is_locked() {
                true => " (locked)",
                false => "",
            },
            match clips.is_empty() {
                true => " empty",
                false => "",
            }
        );
        for clip in clips {
            listed += 1;
            if listed > MOST_LISTED {
                continue;
            }
            let _ = writeln!(text, "  {}", summary(project, &offsets, &clock, clip));
        }
    }
    if listed > MOST_LISTED {
        let _ = writeln!(
            text,
            "… {} more clips; read a shorter span with `from`/`to`.",
            listed - MOST_LISTED
        );
    }
    if project.is_empty() {
        text.push_str("  (no clips yet)\n");
    }
    let markers = project.markers();
    if !markers.is_empty() {
        text.push_str("Timeline markers:\n");
        for (id, marker) in markers.iter() {
            let _ = writeln!(
                text,
                "  {} \"{}\" at {}{} ({}){}",
                id.number(),
                marker.name,
                clock.timecode(marker.at),
                match marker.length > 0 {
                    true => format!(" for {}", seconds(&clock, marker.length)),
                    false => String::new(),
                },
                MARKER_COLORS.name(marker.color),
                match marker.note.is_empty() {
                    true => String::new(),
                    false => format!(": {}", short(&marker.note)),
                }
            );
        }
    }
    let used: BTreeSet<MediaId> = project
        .clips()
        .filter_map(|(_, clip)| clip.media())
        .collect();
    if !used.is_empty() {
        text.push_str("Media:\n");
        for (id, media) in project.all_media().filter(|(id, _)| used.contains(id)) {
            let _ = writeln!(
                text,
                "  m{} {}{}",
                id.number(),
                describe_media(media, project.rate()),
                match view.offline.contains(&id) {
                    true => " · OFFLINE (file missing)",
                    false => "",
                }
            );
        }
    }
    text
}

#[must_use]
pub fn describe_media(media: &Media, rate: video_editor_project::Rate) -> String {
    let mut line = format!(
        "{} · {}",
        media.path().display(),
        timestamp(media.duration())
    );
    match media.picture() {
        Some(picture) => {
            let _ = write!(
                line,
                " · {}×{} {} fps",
                picture.width,
                picture.height,
                number(picture.rate.per_second())
            );
        }
        None => line.push_str(" · no picture"),
    }
    match media.sound() {
        Some(sound) => {
            let _ = write!(
                line,
                " · sound {} Hz {} ch",
                sound.sample_rate, sound.channels
            );
        }
        None => line.push_str(" · no sound"),
    }
    let _ = write!(line, " · {} frames at project rate", media.frames(rate));
    line
}

fn timestamp(duration: Duration) -> String {
    let total = duration.as_secs_f64();
    let minutes = (total / 60.0).floor();
    format!("{}:{:06.3}", minutes as u64, total - minutes * 60.0)
}

fn value(value: Value, shift: (f32, f32)) -> String {
    match value {
        Value::Scalar(scalar) => number(f64::from(scalar)),
        Value::Point(point) => format!(
            "[{}, {}]",
            number(f64::from(point.x + shift.0)),
            number(f64::from(point.y + shift.1))
        ),
        Value::Color(color) => color.to_hex(),
    }
}

fn framed(property: &video_editor_project::Property) -> bool {
    use video_editor_project::{CameraField, PlacementField, Property};
    matches!(
        property,
        Property::Placement(PlacementField::Position) | Property::Camera(CameraField::Interest)
    )
}

#[must_use]
pub fn describe_clip(project: &Project, playhead: i64, id: ClipId) -> Option<String> {
    let (layer, clip) = project.locate(id)?;
    let clock = Clock::of_project(project, playhead);
    let format = project.format();
    let centre = format.center();
    let at = match clip.covers(playhead) {
        true => playhead,
        false => clip.start(),
    };
    let offsets = project.sync_offsets();
    let mut text = format!(
        "layer {layer}: {}\n",
        summary(project, &offsets, &clock, clip)
    );
    let _ = writeln!(text, "Values at {}:", clock.stamp(at));
    if project.is_visual(clip) || clip.camera().is_some() {
        let placement = clip.placement_at(at);
        if clip.camera().is_none() {
            let _ = writeln!(
                text,
                "  position [{}, {}] px (frame top-left is [0, 0]) · anchor [{}, {}] · zoom {} · aspect {} · rotation {}° · opacity {}{}",
                number(f64::from(placement.x + centre.x)),
                number(f64::from(placement.y + centre.y)),
                number(f64::from(placement.anchor.x)),
                number(f64::from(placement.anchor.y)),
                percent(placement.zoom),
                percent(placement.aspect),
                number(f64::from(placement.rotation)),
                percent(placement.opacity),
                match placement.three_d {
                    true => format!(
                        " · 3D depth {} tilt_x {}° tilt_y {}°",
                        number(f64::from(placement.depth)),
                        number(f64::from(placement.tilt_x)),
                        number(f64::from(placement.tilt_y))
                    ),
                    false => String::new(),
                }
            );
        }
    }
    if let Some(art) = clip.art_at(at) {
        match art {
            Art::Text { lettering, reveal } => {
                let _ = writeln!(
                    text,
                    "  text {:?} · font \"{}\" {} px weight {}{} · color {} · align {} · wrap {} · letter_spacing {} · line_spacing {} · outlines {} · shadow {} · band {} · reveal {}",
                    lettering.text,
                    lettering.font,
                    number(f64::from(lettering.size)),
                    lettering.weight,
                    match lettering.italic {
                        true => " italic",
                        false => "",
                    },
                    lettering.color.to_hex(),
                    ALIGNS.name(lettering.align),
                    lettering
                        .wrap_width
                        .map_or("none".to_owned(), |width| format!("{width} px")),
                    number(f64::from(lettering.letter_spacing)),
                    number(f64::from(lettering.line_spacing)),
                    match lettering.outlines.is_empty() {
                        true => "none".to_owned(),
                        false => lettering
                            .outlines
                            .iter()
                            .map(|pen| format!(
                                "{} {} px",
                                pen.color.to_hex(),
                                number(f64::from(pen.width))
                            ))
                            .collect::<Vec<String>>()
                            .join(", "),
                    },
                    lettering.shadow.map_or("none".to_owned(), |shadow| format!(
                        "{} offset [{}, {}] blur {}",
                        shadow.color.to_hex(),
                        number(f64::from(shadow.offset.x)),
                        number(f64::from(shadow.offset.y)),
                        number(f64::from(shadow.blur))
                    )),
                    lettering.band.map_or("none".to_owned(), |band| format!(
                        "{} padding {} radius {}",
                        band.color.to_hex(),
                        number(f64::from(band.padding)),
                        number(f64::from(band.radius))
                    )),
                    percent(reveal)
                );
            }
            Art::Shape {
                shape,
                width,
                height,
                look,
            } => {
                let _ = writeln!(
                    text,
                    "  {shape:?} {}×{} px · fill {} · stroke {}",
                    number(f64::from(width)),
                    number(f64::from(height)),
                    look.fill.map_or("none".to_owned(), |fill| fill.to_hex()),
                    look.outline.map_or("none".to_owned(), |pen| format!(
                        "{} {} px",
                        pen.color.to_hex(),
                        number(f64::from(pen.width))
                    ))
                );
            }
            Art::Line { reach, pen, arrow } => {
                let _ = writeln!(
                    text,
                    "  {} reaching [{}, {}] · {} {} px",
                    match arrow {
                        true => "arrow",
                        false => "line",
                    },
                    number(f64::from(reach.x)),
                    number(f64::from(reach.y)),
                    pen.color.to_hex(),
                    number(f64::from(pen.width))
                );
            }
        }
    }
    if let Some(treatment) = clip.treatment_at(at) {
        if project.carries(clip, Stream::Picture) {
            let _ = writeln!(
                text,
                "  corner radius {} px · flip horizontal {} · flip vertical {}",
                number(f64::from(treatment.radius)),
                treatment.mirror.horizontal,
                treatment.mirror.vertical
            );
        }
        if project.carries(clip, Stream::Sound) {
            let mix = treatment.mix;
            let _ = writeln!(
                text,
                "  volume {} · pan {} · muted {} · fade in {} ({}) · fade out {} ({})",
                percent(mix.volume),
                percent(mix.pan),
                mix.muted,
                seconds(&clock, mix.fade_in.length),
                FADE_SHAPES.name(mix.fade_in.shape),
                seconds(&clock, mix.fade_out.length),
                FADE_SHAPES.name(mix.fade_out.shape)
            );
        }
    }
    if let Some(camera) = clip.camera_at(at) {
        let _ = writeln!(
            text,
            "  interest [{}, {}] px · dolly {} · zoom {} · roll {}° · pan {}° · tilt {}° · angle {}°",
            number(f64::from(camera.interest.x + centre.x)),
            number(f64::from(camera.interest.y + centre.y)),
            number(f64::from(camera.dolly)),
            percent(camera.zoom),
            number(f64::from(camera.roll)),
            number(f64::from(camera.pan)),
            number(f64::from(camera.tilt)),
            number(f64::from(camera.angle))
        );
    }
    if let Some(region) = clip.region() {
        let _ = writeln!(
            text,
            "  area {:?} · feather {} px · inverted {}",
            region.area,
            number(f64::from(region.feather)),
            region.inverted
        );
    }
    for (slot, effect) in clip.effects().iter().enumerate() {
        let settings = serde_json::Value::Object(rikka_assist_effects::settings_of(&effect.effect));
        let _ = writeln!(
            text,
            "  effect slot {} {}{}: {settings}",
            slot + 1,
            rikka_assist_effects::name_of(effect.effect.kind()),
            match effect.enabled {
                true => "",
                false => " (disabled)",
            }
        );
    }
    for property in clip.properties() {
        let Some(channel) = clip.channel(&property) else {
            continue;
        };
        let frames = channel.frames();
        if frames.is_empty() {
            continue;
        }
        let shift = match framed(&property) {
            true => (centre.x, centre.y),
            false => (0.0, 0.0),
        };
        let shown: Vec<String> = frames
            .iter()
            .take(MOST_KEYS)
            .filter_map(|local| {
                let value = channel.value(*local)?;
                Some(format!(
                    "{} {}",
                    clock.timecode(clip.start() + local),
                    self::value(value, shift)
                ))
            })
            .collect();
        let _ = writeln!(
            text,
            "  keys of {}: {}{}",
            property_name(&property),
            shown.join(", "),
            match frames.len() > MOST_KEYS {
                true => format!(" … {} keys in all", frames.len()),
                false => String::new(),
            }
        );
    }
    let presets = clip.animation_presets();
    for (way, preset) in [("in", presets.in_preset), ("out", presets.out_preset)] {
        if let Some(preset) = preset {
            let _ = writeln!(
                text,
                "  {way} animation {} for {} · direction {}{}",
                ANIMATIONS.name(preset.kind),
                seconds(&clock, preset.length),
                DIRECTIONS.name(preset.direction),
                match preset.letters {
                    Some(letters) => format!(
                        " · letters {} frames apart",
                        number(f64::from(letters.delay))
                    ),
                    None => String::new(),
                }
            );
        }
    }
    if let Some(preset) = presets.loop_preset {
        let _ = writeln!(
            text,
            "  loop {} every {}",
            LOOPS.name(preset.kind),
            seconds(&clock, preset.period)
        );
    }
    for (id, marker) in clip.markers().iter() {
        let _ = writeln!(
            text,
            "  clip marker {} \"{}\" at {} ({})",
            id.number(),
            marker.name,
            clip.marker_span(marker)
                .map_or("outside the clip".to_owned(), |span| clock
                    .timecode(span.start)),
            MARKER_COLORS.name(marker.color)
        );
    }
    Some(text)
}

#[must_use]
pub fn frame_label(clock: &Clock, frame: i64) -> String {
    clock.timecode(frame)
}

fn moment(clock: &Clock, offset: i64, at: Duration) -> String {
    clock.timecode(offset + clock.rate.frames_in(at))
}

#[must_use]
pub fn describe_hearing(
    hearing: &Hearing,
    order: &ListenOrder,
    clock: &Clock,
    offset: i64,
    window: Option<std::ops::Range<Duration>>,
    what: &str,
) -> String {
    let loudness = &hearing.loudness;
    let level = |value: Option<f32>, unit: &str| {
        value.map_or("silent".to_owned(), |value| format!("{value:.1} {unit}"))
    };
    let within = |at: Duration| window.as_ref().is_none_or(|window| window.contains(&at));
    let mut text = String::new();
    if let Some(window) = &window {
        let _ = writeln!(
            text,
            "From {} to {}: integrated {}; quiet stretches, beats and the curve below keep to this span. The whole file:",
            moment(clock, offset, window.start),
            moment(clock, offset, window.end),
            level(loudness.integrated_over(window.clone()), "LUFS")
        );
    }
    let _ = writeln!(
        text,
        "{what}, {} long: integrated {} · range {} · true peak {} · sample peak {} · loudest moment {} · loudest 3 s {}",
        timestamp(hearing.duration),
        level(loudness.integrated, "LUFS"),
        loudness
            .range
            .map_or("n/a".to_owned(), |range| format!("{range:.1} LU")),
        level(loudness.true_peak, "dBTP"),
        level(loudness.sample_peak, "dBFS"),
        level(loudness.momentary_max, "LUFS"),
        level(loudness.short_term_max, "LUFS"),
    );
    let shortest = order
        .shortest
        .frames(clock.rate)
        .map_or(Duration::from_millis(400), |frames| {
            clock.rate.start_of(frames.max(1))
        });
    let silences: Vec<_> = hearing
        .levels
        .silences(order.silence, shortest)
        .into_iter()
        .filter(|silence| {
            window
                .as_ref()
                .is_none_or(|window| silence.start < window.end && window.start < silence.end)
        })
        .collect();
    let _ = write!(
        text,
        "Quiet below {} dBFS for at least {}: ",
        number(f64::from(order.silence)),
        timestamp(shortest)
    );
    match silences.is_empty() {
        true => text.push_str("none\n"),
        false => {
            let listed: Vec<String> = silences
                .iter()
                .take(MOST_LISTED)
                .map(|silence| {
                    format!(
                        "{}–{}",
                        moment(clock, offset, silence.start),
                        moment(clock, offset, silence.end)
                    )
                })
                .collect();
            let _ = writeln!(
                text,
                "{}{}",
                listed.join(", "),
                match silences.len() > MOST_LISTED {
                    true => format!(" … {} in all", silences.len()),
                    false => String::new(),
                }
            );
        }
    }
    if order.beats {
        let tempo = &hearing.tempo;
        match tempo.bpm {
            Some(bpm) => {
                let kept: Vec<Duration> = tempo
                    .beats
                    .iter()
                    .copied()
                    .filter(|beat| within(*beat))
                    .collect();
                let beats: Vec<String> = kept
                    .iter()
                    .take(MOST_LISTED)
                    .map(|beat| moment(clock, offset, *beat))
                    .collect();
                let _ = writeln!(
                    text,
                    "Tempo {} BPM; beats at {}{}",
                    number(f64::from(bpm)),
                    beats.join(", "),
                    match kept.len() > MOST_LISTED {
                        true => format!(" … {} in all", kept.len()),
                        false => String::new(),
                    }
                );
            }
            None => text.push_str("No steady tempo.\n"),
        }
        let onsets: Vec<String> = tempo
            .onsets
            .iter()
            .copied()
            .filter(|onset| within(*onset))
            .take(MOST_LISTED)
            .map(|onset| moment(clock, offset, onset))
            .collect();
        let _ = writeln!(text, "Onsets (hits) at {}", onsets.join(", "));
    }
    if order.curve > 0 {
        let series: Vec<(Duration, Option<f32>)> = loudness
            .short_term
            .iter()
            .enumerate()
            .map(|(index, value)| (rikka_audio_analysis::SHORT_TERM_STEP * index as u32, *value))
            .filter(|(at, _)| within(*at))
            .collect();
        let step = series.len().div_ceil(order.curve as usize).max(1);
        let points: Vec<String> = series
            .iter()
            .step_by(step)
            .map(|(at, value)| {
                let at = *at;
                format!(
                    "{} {}",
                    moment(clock, offset, at),
                    value.map_or("-inf".to_owned(), |value| format!("{value:.1}"))
                )
            })
            .collect();
        let _ = writeln!(
            text,
            "Short-term loudness (LUFS over 3 s): {}",
            points.join(", ")
        );
    }
    text
}

#[must_use]
pub fn describe_shots(shots: &Shots, clock: &Clock) -> String {
    let spans = shots.spans();
    let mut text = format!("{} shot(s), times in the media:\n", spans.len());
    for (index, span) in spans.iter().enumerate().take(MOST_LISTED) {
        let _ = writeln!(
            text,
            "  {}. {}–{} ({})",
            index + 1,
            moment(clock, 0, span.start),
            moment(clock, 0, span.end),
            timestamp(span.end - span.start)
        );
    }
    if spans.len() > MOST_LISTED {
        let _ = writeln!(text, "  … {} shots in all", spans.len());
    }
    text
}
