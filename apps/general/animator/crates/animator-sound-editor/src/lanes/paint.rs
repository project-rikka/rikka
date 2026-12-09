use std::collections::BTreeSet;

use animator_sound::{Arrangement, ClipEdge, ClipId, SoundClip, SoundSetting, SoundTrack, TrackId};
use animator_timeline::{Geometry, NAMES_WIDTH, paint_ruler, paint_selection};
use animator_transport::{Scale, Transport};
use animator_ui::{centred, disc, track_tint as tint};
use rikka_app::prelude::*;
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_timeline::{KeyGlyph, KeyShape};
use rikka_ui::motion;

use crate::board::Reorder;
use crate::geometry::{ClipPart, Frame, TITLE_STRIP, Target, level_y};

const LINE: f32 = 1.0;
const VOLUME_LINE: f32 = 1.5;
const VOLUME_LIT: f32 = 2.5;
const KEY: f32 = 9.0;
const KEY_LIT: f32 = 12.0;
const FADE_KNOB: f32 = 3.5;
const FADE_KNOB_LIT: f32 = 5.0;
const CLIP_RADIUS: f32 = 4.0;
const PICK_RIM: f32 = 2.0;
const TITLE: f32 = 11.0;
const TITLE_LINE: f32 = 14.0;
const TITLE_INSET: f32 = 5.0;
const WAVE_STEP: f32 = 1.0;
const WAVE_SAMPLE: f32 = 2.0;
const CLOSE_TO_END: f64 = 1e-6;
const HINT: f32 = 13.0;
const HINT_LINE: f32 = 18.0;
const STRIPE: f32 = 0.025;
const CHOSEN: f32 = 0.08;
const QUIET: f32 = 0.45;
const FADE_SHADE: f32 = 0.35;
const FADE_STEPS: usize = 16;
const DROP_MARK: f32 = 2.0;
const EDGE_LIT: f32 = 3.0;

pub(crate) struct Scene<'a> {
    pub(crate) frame: Frame,
    pub(crate) shown: &'a Arrangement,
    pub(crate) chosen: Option<TrackId>,
    pub(crate) picked: &'a BTreeSet<ClipId>,
    pub(crate) lit: Option<Target>,
    pub(crate) dragged: &'a BTreeSet<ClipId>,
    pub(crate) reorder: Option<Reorder>,
    pub(crate) first: bool,
    pub(crate) transport: &'a Transport,
}

pub(crate) fn backdrop(ctx: &mut PaintCtx<'_>, geometry: &Geometry) {
    let palette = palette();
    let bounds = geometry.bounds;
    ctx.draw_quad(
        Quad::new(Rect::new(
            bounds.x(),
            bounds.y(),
            NAMES_WIDTH,
            bounds.height(),
        ))
        .fill(palette.surface_variant),
    );
    ctx.draw_quad(Quad::new(geometry.keys()).fill(palette.surface));
}

pub(crate) fn tracks(ctx: &mut PaintCtx<'_>, scene: &Scene<'_>) {
    let lanes = scene.frame.lanes();
    let order: Vec<TrackId> = scene
        .shown
        .tracks()
        .iter()
        .map(|track| track.id())
        .collect();
    ctx.clipped(lanes, |ctx| {
        for (index, track) in scene.shown.tracks().iter().enumerate() {
            let top = track_top(ctx, scene, &order, index);
            let audible = scene.shown.is_audible(track);
            lane(ctx, scene, index, track, top, audible);
        }
    });
}

fn track_top(ctx: &mut PaintCtx<'_>, scene: &Scene<'_>, order: &[TrackId], index: usize) -> f32 {
    let id = order[index];
    let resting = scene.frame.track_top(index)
        + scene
            .reorder
            .map_or(0.0, |reorder| reorder.offset(order, index));
    let key = ("track-top", id.number());
    let held = scene.reorder.is_some_and(|reorder| reorder.track == id);
    match held || scene.first {
        true => {
            ctx.jump(key, resting);
            resting
        }
        false => ctx.animate_curve(key, resting, motion::GLIDE),
    }
}

fn lane(
    ctx: &mut PaintCtx<'_>,
    scene: &Scene<'_>,
    index: usize,
    track: &SoundTrack,
    top: f32,
    audible: bool,
) {
    let palette = palette();
    let shift = top - scene.frame.track_top(index);
    let rect = scene.frame.track(index).translate(Point::new(0.0, shift));
    if index % 2 == 1 {
        ctx.draw_quad(Quad::new(rect).fill(palette.text.scale_alpha(STRIPE)));
    }
    let chosen = ctx.animate_curve(
        ("chosen", track.id().number()),
        match scene.chosen == Some(track.id()) {
            true => CHOSEN,
            false => 0.0,
        },
        motion::COLOR,
    );
    if chosen > 0.0 {
        ctx.draw_quad(Quad::new(rect).fill(palette.accent.scale_alpha(chosen)));
    }
    ctx.draw_quad(
        Quad::new(Rect::new(rect.x(), rect.max_y() - LINE, rect.width(), LINE))
            .fill(palette.outline.scale_alpha(0.5)),
    );
    let quiet = match audible {
        true => 1.0,
        false => QUIET,
    };
    let quiet = ctx.animate_curve(("audible", track.id().number()), quiet, motion::COLOR);
    ctx.with_opacity(quiet, |ctx| {
        for clip in track.clips() {
            self::clip(ctx, scene, index, track, clip, shift);
        }
        volume(ctx, scene, index, track, shift);
    });
}

fn clip(
    ctx: &mut PaintCtx<'_>,
    scene: &Scene<'_>,
    index: usize,
    track: &SoundTrack,
    clip: &SoundClip,
    shift: f32,
) {
    let palette = palette();
    let resting = scene
        .frame
        .clip(index, clip)
        .translate(Point::new(0.0, shift));
    let key = clip.id().number();
    let rect = match scene.dragged.contains(&clip.id()) || scene.first {
        true => {
            ctx.jump(("clip-x", key), resting.x());
            ctx.jump(("clip-w", key), resting.width());
            resting
        }
        false => Rect::new(
            ctx.animate_curve(("clip-x", key), resting.x(), motion::GLIDE),
            resting.y(),
            ctx.animate_curve(("clip-w", key), resting.width(), motion::GLIDE),
            resting.height(),
        ),
    };
    let shown = match scene.first {
        true => ctx.presence(("clip", key), true, motion::ARRIVAL, motion::POP_OUT),
        false => ctx.progress(("clip", key), true, motion::ARRIVAL, motion::POP_OUT),
    };
    if !rect.intersects(&scene.frame.lanes()) {
        return;
    }
    let tint = tint(index);
    ctx.with_opacity(shown, |ctx| {
        ctx.draw_quad(
            Quad::new(rect)
                .radius(CLIP_RADIUS)
                .fill(tint.scale_alpha(0.28))
                .stroke(LINE, tint.scale_alpha(0.8)),
        );
        let title = Rect::new(rect.x(), rect.y(), rect.width(), TITLE_STRIP);
        ctx.clipped(rect, |ctx| {
            ctx.draw_quad(Quad::new(title).fill(tint.scale_alpha(0.45)));
            let name = clip
                .media()
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            ctx.draw_text(
                Rect::new(
                    rect.x() + TITLE_INSET,
                    rect.y() + (TITLE_STRIP - TITLE_LINE) / 2.0,
                    (rect.width() - TITLE_INSET * 2.0).max(0.0),
                    TITLE_LINE,
                ),
                TextRun::new(name, TITLE).no_wrap(),
                palette.text,
            );
            wave(ctx, scene, clip, rect, tint);
            fades(ctx, clip, rect, scene.frame.seconds_per_pixel());
        });
        let picked = ctx.animate_curve(
            ("picked", key),
            match scene.picked.contains(&clip.id()) {
                true => 1.0,
                false => 0.0,
            },
            motion::COLOR,
        );
        if picked > 0.0 {
            ctx.draw_quad(
                Quad::new(rect)
                    .radius(CLIP_RADIUS)
                    .stroke(PICK_RIM, palette.accent.scale_alpha(picked)),
            );
        }
        let lit = |part: ClipPart| {
            scene.lit
                == Some(Target::Clip {
                    track: track.id(),
                    clip: clip.id(),
                    part,
                })
        };
        for edge in [ClipEdge::Start, ClipEdge::End] {
            if lit(ClipPart::Edge(edge)) {
                let x = match edge {
                    ClipEdge::Start => rect.min_x(),
                    ClipEdge::End => rect.max_x() - EDGE_LIT,
                };
                ctx.draw_quad(
                    Quad::new(Rect::new(x, rect.y(), EDGE_LIT, rect.height())).fill(palette.accent),
                );
            }
            let at = scene.frame.fade_handle(index, clip, edge);
            let at = Point::new(at.x - resting.x() + rect.x(), at.y + shift);
            let size = ctx.animate_curve(
                ("fade-knob", key, edge == ClipEdge::Start),
                match lit(ClipPart::Fade(edge)) {
                    true => FADE_KNOB_LIT,
                    false => FADE_KNOB,
                },
                motion::MORPH,
            );
            ctx.draw_quad(disc(at, size).fill(palette.surface).stroke(LINE, tint));
        }
    });
}

fn wave(ctx: &mut PaintCtx<'_>, scene: &Scene<'_>, clip: &SoundClip, rect: Rect, tint: Color) {
    let band = Rect::new(
        rect.x(),
        rect.y() + TITLE_STRIP,
        rect.width(),
        (rect.height() - TITLE_STRIP).max(0.0),
    );
    let lanes = scene.frame.lanes();
    let from = band.min_x().max(lanes.min_x());
    let to = band.max_x().min(lanes.max_x());
    if to <= from {
        return;
    }
    let Some(waveform) = scene.transport.waveform(clip.media()) else {
        return;
    };
    let middle = band.center().y;
    let half = band.height() / 2.0;
    let per_pixel = scene.frame.seconds_per_pixel();
    let bars = waveform.with_peaks(|peaks| {
        let rate = f64::from(peaks.rate());
        let mut bars = Vec::new();
        let mut x = from;
        while x < to {
            let time = clip.start() + f64::from(x - band.x()) * per_pixel;
            let source = clip.source_at(time);
            let span = (source * rate) as u64
                ..((source + per_pixel * f64::from(WAVE_SAMPLE)) * rate) as u64 + 1;
            if let Some(summary) = peaks.mixed(span) {
                let gain = clip.gain_at(time.min(clip.end() - CLOSE_TO_END));
                let top = middle - Scale::Logarithmic.level(summary.high, gain) * half;
                let bottom = middle + Scale::Logarithmic.level(summary.low, gain) * half;
                bars.push(Rect::new(x, top, WAVE_STEP, (bottom - top).max(LINE)));
            }
            x += WAVE_SAMPLE;
        }
        bars
    });
    let colour = tint.scale_alpha(0.85);
    for bar in bars.unwrap_or_default() {
        ctx.draw_quad(Quad::new(bar).fill(colour));
    }
}

fn fades(ctx: &mut PaintCtx<'_>, clip: &SoundClip, rect: Rect, per_pixel: f64) {
    let shade = Color::BLACK.scale_alpha(FADE_SHADE);
    let line = palette().text.scale_alpha(0.7);
    for edge in [ClipEdge::Start, ClipEdge::End] {
        let fade = clip.fade(edge);
        if fade.is_none() {
            continue;
        }
        let width = ((fade.length / per_pixel) as f32).min(rect.width());
        let points: Vec<Point> = (0..=FADE_STEPS)
            .map(|step| {
                let progress = step as f32 / FADE_STEPS as f32;
                let gain = fade.shape.rise(f64::from(progress)) as f32;
                let x = match edge {
                    ClipEdge::Start => rect.min_x() + width * progress,
                    ClipEdge::End => rect.max_x() - width * progress,
                };
                Point::new(x, rect.max_y() - gain * rect.height())
            })
            .collect();
        for pair in points.windows(2) {
            let (one, two) = (pair[0], pair[1]);
            let left = one.x.min(two.x);
            let column = Rect::new(
                left,
                rect.y(),
                (one.x - two.x).abs(),
                one.y.min(two.y) - rect.y(),
            );
            ctx.draw_quad(Quad::new(column).fill(shade));
            ctx.draw_segment(one, two, LINE, line);
        }
    }
}

fn volume(ctx: &mut PaintCtx<'_>, scene: &Scene<'_>, index: usize, track: &SoundTrack, shift: f32) {
    let palette = palette();
    let band = scene.frame.band(index).translate(Point::new(0.0, shift));
    let automation = track.automation();
    let lit_line =
        matches!(scene.lit, Some(Target::Volume { track: lit, .. }) if lit == track.id());
    let width = ctx.animate_curve(
        ("volume-line", track.id().number()),
        match lit_line {
            true => VOLUME_LIT,
            false => VOLUME_LINE,
        },
        motion::HOVER,
    );
    let colour = palette.warning;
    let lanes = scene.frame.lanes();
    let rate = f64::from(FRAMES_PER_SECOND);
    let mut previous: Option<Point> = None;
    let mut x = lanes.min_x();
    while x <= lanes.max_x() {
        let frame = (scene.frame.time_at(x) * rate) as f32;
        let point = Point::new(
            x,
            level_y(band, automation.value_at(SoundSetting::Volume, frame)),
        );
        if let Some(previous) = previous {
            ctx.draw_segment(previous, point, width, colour);
        }
        previous = Some(point);
        x += 4.0;
    }
    for key in automation.tracks().keys(&SoundSetting::Volume) {
        let at = Point::new(
            scene.frame.axis.x_of(key.frame as f32),
            level_y(band, key.value),
        );
        let lit = scene.lit
            == Some(Target::VolumeKey {
                track: track.id(),
                frame: key.frame,
            });
        let size = ctx.animate_curve(
            ("volume-key", track.id().number(), key.frame),
            match lit {
                true => KEY_LIT,
                false => KEY,
            },
            motion::MORPH,
        );
        KeyGlyph::whole(KeyShape::Diamond).paint(ctx, at, size, colour);
    }
}

pub(crate) fn ghosts(
    ctx: &mut PaintCtx<'_>,
    ghosts: &[(ClipId, Rect, usize)],
    lanes: Rect,
) -> Vec<ClipId> {
    let mut gone = Vec::new();
    ctx.clipped(lanes, |ctx| {
        for (id, rect, index) in ghosts {
            let shown = ctx.progress(
                ("clip", id.number()),
                false,
                motion::ARRIVAL,
                motion::POP_OUT,
            );
            if shown <= 0.0 {
                gone.push(*id);
                continue;
            }
            let tint = tint(*index);
            ctx.with_opacity(shown, |ctx| {
                ctx.draw_quad(
                    Quad::new(*rect)
                        .radius(CLIP_RADIUS)
                        .fill(tint.scale_alpha(0.28))
                        .stroke(LINE, tint.scale_alpha(0.8)),
                );
            });
        }
    });
    gone
}

pub(crate) fn empty(ctx: &mut PaintCtx<'_>, lanes: Rect, empty: bool) {
    let shown = ctx.presence("empty", empty, motion::ARRIVAL, motion::POP_OUT);
    if shown <= 0.0 {
        return;
    }
    let muted = palette().text_muted;
    ctx.with_opacity(shown, |ctx| {
        centred(
            ctx,
            lanes,
            TextRun::new(tr!("animator.sound.empty").to_string(), HINT),
            HINT_LINE,
            muted,
        );
    });
}

pub(crate) fn ruler(ctx: &mut PaintCtx<'_>, geometry: &Geometry, length: u32) {
    paint_ruler(ctx, geometry, length);
}

pub(crate) fn selection(ctx: &mut PaintCtx<'_>, geometry: &Geometry, area: Rect) {
    paint_selection(ctx, geometry, area);
}

pub(crate) fn drop_mark(ctx: &mut PaintCtx<'_>, frame: &Frame, index: usize, time: f64) {
    let accent = palette().accent;
    let x = frame.x_of(time);
    let body = frame.body(index);
    ctx.clipped(frame.lanes(), |ctx| {
        ctx.draw_quad(Quad::new(body).fill(accent.scale_alpha(0.08)));
        ctx.draw_quad(
            Quad::new(Rect::new(
                x - DROP_MARK / 2.0,
                body.y(),
                DROP_MARK,
                body.height(),
            ))
            .fill(accent),
        );
    });
}

pub(crate) fn edges(ctx: &mut PaintCtx<'_>, geometry: &Geometry) {
    let palette = palette();
    let bounds = geometry.bounds;
    let keys = geometry.keys();
    ctx.draw_quad(
        Quad::new(Rect::new(
            keys.min_x() - LINE,
            bounds.y(),
            LINE,
            bounds.height(),
        ))
        .fill(palette.outline),
    );
    ctx.draw_quad(
        Quad::new(Rect::new(
            bounds.x(),
            keys.min_y() - LINE,
            bounds.width(),
            LINE,
        ))
        .fill(palette.outline),
    );
}
