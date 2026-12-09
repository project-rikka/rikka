use animator_sound::{SoundSetting, TrackId};
use animator_stage::SpeakerFrame;
use animator_ui::{disc, dotted};
use rikka_app::prelude::*;
use rikka_model::glam::Vec3;
use rikka_ui::motion;

use crate::Gesture;
use crate::prop::{Part, Rig, Slide};
use crate::strokes::{AXIS_TINTS, line, polyline, ring};

const IDLE: f32 = 0.7;
const TIP: f32 = 4.0;
const BODY: f32 = 7.0;
const BODY_LIT: f32 = 9.0;
const MARK: f32 = 5.0;
const MARK_LIT: f32 = 6.5;
const MARK_REACH: f32 = 10.0;
const OUTLINE: f32 = 1.5;
const ANCHOR: f32 = 3.0;
const FARTHEST_RING: f32 = 60.0;
const QUIET: f32 = 0.4;
const LABEL: f32 = 11.0;
const LABEL_LINE: f32 = 14.0;
const LABEL_GAP: f32 = 4.0;
const LABEL_PAD: f32 = 4.0;
const SHOWN: f32 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub struct SpeakerMark {
    pub track: TrackId,
    pub name: String,
    pub tint: Color,
    pub audible: bool,
}

pub(crate) struct Speakers<'a> {
    pub(crate) frames: &'a [SpeakerFrame],
    pub(crate) marks: &'a [SpeakerMark],
    pub(crate) chosen: Option<TrackId>,
    pub(crate) rect: Rect,
}

impl Speakers<'_> {
    fn shown(&self) -> impl Iterator<Item = (&SpeakerFrame, &SpeakerMark)> {
        self.marks.iter().filter_map(|mark| {
            self.frames
                .iter()
                .find(|frame| frame.track == mark.track)
                .map(|frame| (frame, mark))
        })
    }

    fn mark_at(&self, at: Point) -> Option<TrackId> {
        self.shown()
            .filter(|(frame, _)| Some(frame.track) != self.chosen)
            .filter_map(|(frame, _)| {
                let rig = rig(frame, self.rect);
                let centre = rig.lens.project(rig.origin)?;
                let distance = centre.distance(at);
                (distance <= MARK_REACH).then_some((frame.track, distance))
            })
            .min_by(|one, two| one.1.total_cmp(&two.1))
            .map(|(track, _)| track)
    }
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    track: TrackId,
    part: Part,
    rig: Rig,
    start: Vec3,
    slide: Slide,
    moved: Option<Vec3>,
}

#[derive(Debug, Default)]
pub(crate) struct SpeakerGizmo {
    drag: Option<Drag>,
    lit: Option<Part>,
    lit_mark: Option<TrackId>,
    painted: Vec<(SpeakerFrame, SpeakerMark)>,
    ghosts: Vec<(SpeakerFrame, SpeakerMark)>,
}

fn rig(frame: &SpeakerFrame, rect: Rect) -> Rig {
    Rig::at(frame.view_projection, frame.parent, frame.position, rect)
}

impl SpeakerGizmo {
    fn shown(&self) -> Option<Part> {
        self.drag.as_ref().map(|drag| drag.part).or(self.lit)
    }

    pub(crate) fn press(&mut self, frame: &SpeakerFrame, rect: Rect, at: Point) -> bool {
        let rig = rig(frame, rect);
        let (Some(part), Some(centre)) = (rig.hit_sliding(at), rig.lens.project(rig.origin)) else {
            return false;
        };
        let Some(slide) = rig.slide(part, centre, at) else {
            return false;
        };
        self.drag = Some(Drag {
            track: frame.track,
            part,
            rig,
            start: frame.position,
            slide,
            moved: None,
        });
        true
    }

    pub(crate) fn choose(&self, speakers: &Speakers<'_>, at: Point) -> Option<Gesture> {
        speakers.mark_at(at).map(Gesture::ChooseTrack)
    }

    pub(crate) fn travel(&mut self, at: Point) -> Option<Gesture> {
        let drag = self.drag.as_mut()?;
        let rig = drag.rig;
        let position = drag.start + drag.slide.shift(&rig, at);
        drag.moved = Some(position);
        Some(Gesture::DraftSound {
            track: drag.track,
            levels: levels(position).to_vec(),
        })
    }

    pub(crate) fn release(&mut self) -> Option<Gesture> {
        let drag = self.drag.take()?;
        let moved = drag.moved.filter(|moved| *moved != drag.start)?;
        Some(Gesture::Sound {
            track: drag.track,
            levels: levels(moved).to_vec(),
        })
    }

    pub(crate) fn cancel(&mut self) -> Option<Gesture> {
        let drag = self.drag.take()?;
        Some(Gesture::RevertSound {
            track: drag.track,
            levels: levels(drag.start).to_vec(),
        })
    }

    pub(crate) fn hover(&mut self, speakers: &Speakers<'_>, at: Option<Point>) -> bool {
        let chosen = speakers
            .chosen
            .and_then(|track| speakers.frames.iter().find(|frame| frame.track == track));
        let lit = chosen
            .zip(at)
            .and_then(|(frame, at)| rig(frame, speakers.rect).hit_sliding(at));
        let lit_mark = at
            .filter(|_| lit.is_none())
            .and_then(|at| speakers.mark_at(at));
        let changed = self.lit != lit || self.lit_mark != lit_mark;
        self.lit = lit;
        self.lit_mark = lit_mark;
        changed
    }

    pub(crate) fn paint(&mut self, ctx: &mut PaintCtx<'_>, speakers: &Speakers<'_>) {
        let mut current: Vec<(SpeakerFrame, SpeakerMark)> = speakers
            .shown()
            .map(|(frame, mark)| (*frame, mark.clone()))
            .collect();
        current.sort_by_key(|(frame, _)| Some(frame.track) == speakers.chosen);
        let stays = |track: TrackId, list: &[(SpeakerFrame, SpeakerMark)]| {
            list.iter().any(|(frame, _)| frame.track == track)
        };
        for (frame, mark) in std::mem::take(&mut self.painted) {
            if !stays(frame.track, &current) && !stays(frame.track, &self.ghosts) {
                self.ghosts.push((frame, mark));
            }
        }
        self.ghosts
            .retain(|(frame, _)| !stays(frame.track, &current));
        let looks = Looks {
            rect: speakers.rect,
            chosen: speakers.chosen,
            part: self.shown(),
            mark: self.lit_mark,
        };
        let ghosts = &self.ghosts;
        let mut gone = Vec::new();
        ctx.clipped(speakers.rect, |ctx| {
            for (frame, mark) in ghosts {
                let presence = ctx.progress(
                    ("speaker", frame.track),
                    false,
                    motion::POP,
                    motion::POP_OUT,
                );
                match presence > 0.0 {
                    true => draw(ctx, frame, mark, presence, &looks),
                    false => gone.push(frame.track),
                }
            }
            for (frame, mark) in &current {
                let presence =
                    ctx.progress(("speaker", frame.track), true, motion::POP, motion::POP_OUT);
                draw(ctx, frame, mark, presence, &looks);
            }
        });
        self.ghosts
            .retain(|(frame, _)| !gone.contains(&frame.track));
        self.painted = current;
    }
}

struct Looks {
    rect: Rect,
    chosen: Option<TrackId>,
    part: Option<Part>,
    mark: Option<TrackId>,
}

fn levels(position: Vec3) -> [(SoundSetting, f32); 3] {
    [
        (SoundSetting::X, position.x),
        (SoundSetting::Y, position.y),
        (SoundSetting::Z, position.z),
    ]
}

fn draw(
    ctx: &mut PaintCtx<'_>,
    frame: &SpeakerFrame,
    mark: &SpeakerMark,
    presence: f32,
    looks: &Looks,
) {
    let rig = rig(frame, looks.rect);
    let Some(centre) = rig.lens.project(rig.origin) else {
        return;
    };
    let track = frame.track;
    let is_chosen = looks.chosen == Some(track);
    let chosen = ctx.animate_curve(
        ("speaker-chosen", track),
        f32::from(u8::from(is_chosen)),
        motion::COLOR,
    );
    let audible = ctx.animate_curve(
        ("speaker-audible", track),
        match mark.audible {
            true => 1.0,
            false => QUIET,
        },
        motion::COLOR,
    );
    let size = ctx.animate_curve(
        ("speaker-body", track),
        match (
            is_chosen,
            is_chosen && looks.part == Some(Part::Free),
            looks.mark == Some(track),
        ) {
            (true, true, _) => BODY_LIT,
            (true, false, _) => BODY,
            (false, _, true) => MARK_LIT,
            (false, _, false) => MARK,
        },
        motion::MORPH,
    );
    let part = looks.part.filter(|_| is_chosen);
    ctx.popped(presence, centre, |ctx| {
        ctx.with_opacity(audible, |ctx| {
            if chosen > SHOWN {
                rigging(ctx, frame, &rig, mark.tint, part, chosen);
            }
            ctx.draw_quad(
                disc(centre, size)
                    .fill(mark.tint.scale_alpha(0.9))
                    .stroke(OUTLINE, Color::WHITE.scale_alpha(0.9)),
            );
            let glyph = size * 1.4;
            ctx.draw_icon_source(
                Rect::from_center(centre, Size::new(glyph, glyph)),
                &IconSource::from(MaterialSymbol::SPEAKER),
                glyph,
                Color::WHITE,
            );
            label(ctx, centre, size, mark);
        });
    });
}

fn label(ctx: &mut PaintCtx<'_>, centre: Point, size: f32, mark: &SpeakerMark) {
    let run = TextRun::new(mark.name.clone(), LABEL).no_wrap();
    let width = measure_text(&run, None).width;
    let top = centre.y + size + LABEL_GAP;
    let pill = Rect::new(
        centre.x - width / 2.0 - LABEL_PAD,
        top,
        width + LABEL_PAD * 2.0,
        LABEL_LINE,
    );
    ctx.draw_quad(
        Quad::new(pill)
            .radius(LABEL_LINE / 2.0)
            .fill(palette().surface.scale_alpha(0.8)),
    );
    ctx.draw_text(
        Rect::new(pill.x() + LABEL_PAD, top, width + 2.0, LABEL_LINE),
        run,
        mark.tint,
    );
}

fn rigging(
    ctx: &mut PaintCtx<'_>,
    frame: &SpeakerFrame,
    rig: &Rig,
    tint: Color,
    lit: Option<Part>,
    shown: f32,
) {
    let palette = palette();
    let paint = |part: Part, base: Color| match lit == Some(part) {
        true => base.scale_alpha(shown),
        false => base.scale_alpha(IDLE * shown),
    };
    let attenuation = frame.attenuation;
    for (distance, alpha) in [
        (attenuation.reference_distance(), 0.6),
        (attenuation.maximum_distance(), 0.3),
    ] {
        if distance <= FARTHEST_RING {
            ring(
                ctx,
                &rig.lens,
                rig.origin,
                Vec3::Y,
                distance,
                tint.scale_alpha(alpha * shown),
            );
        }
    }
    if frame.attached
        && let (Some(holder), Some(source)) = (
            rig.lens.project(frame.parent.transform_point3(Vec3::ZERO)),
            rig.lens.project(rig.origin),
        )
    {
        let warning = palette.warning.scale_alpha(shown);
        dotted(ctx, holder, source, warning);
        ctx.draw_quad(disc(holder, ANCHOR).fill(warning));
    }
    for (axis, base) in AXIS_TINTS.into_iter().enumerate() {
        let corners = rig.plane_corners(axis);
        let points = corners.iter().chain(corners.first()).copied();
        polyline(ctx, &rig.lens, points, paint(Part::Plane(axis), base));
    }
    let Some(centre) = rig.lens.project(rig.origin) else {
        return;
    };
    for (axis, base) in AXIS_TINTS.into_iter().enumerate() {
        let Some(end) = rig.lens.project(rig.arm(axis)) else {
            continue;
        };
        let colour = paint(Part::Axis(axis), base);
        line(ctx, centre, end, colour);
        ctx.draw_quad(disc(end, TIP).fill(colour));
    }
}
