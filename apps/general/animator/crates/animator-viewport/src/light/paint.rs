use animator_look::world::{LightKind, LightLook};
use animator_stage::{Lens, LightMark};
use animator_ui::disc;
use rikka_app::prelude::*;
use rikka_model::glam::Vec3;

use crate::light::{AIM_RINGS, Grip, LightGizmo, Lights, Rigs, pickable};
use crate::rig::{Handles, paint_rig};
use crate::strokes::{AXIS_TINTS, basis, line, on_circle, polyline, ring};

const TINT: Color = Color::rgb(1.0, 0.85, 0.42);
const ICON: f32 = 8.0;
const ICON_LIT: f32 = 10.0;
const ICON_CHOSEN: f32 = 11.0;
const GLYPH: f32 = 1.5;
const OUTLINE: f32 = 1.5;
const HALO: f32 = 1.5;
const TICK: f32 = 26.0;
const KNOB: f32 = 5.0;
const KNOB_LIT: f32 = 7.0;
const IDLE: f32 = 0.7;
const SHOWN: f32 = 0.01;
const SHAPE: f32 = 0.75;
const CONE_SHOWN: f32 = 1.5;
const WIDEST_CONE: f32 = 1.4;
const CONE_EDGES: usize = 4;
const RAY: f32 = 90.0;
const RAY_SPREAD: f32 = 10.0;

#[derive(Clone, Debug)]
struct Icon {
    key: Vec<u32>,
    mark: LightMark,
}

#[derive(Debug, Default)]
pub(crate) struct Painted {
    shown: Vec<Icon>,
    ghosts: Vec<Icon>,
}

impl Painted {
    fn settle(&mut self, current: &[Icon]) {
        let stays = |key: &[u32], list: &[Icon]| list.iter().any(|icon| icon.key == key);
        for icon in std::mem::take(&mut self.shown) {
            if !stays(&icon.key, current) && !stays(&icon.key, &self.ghosts) {
                self.ghosts.push(icon);
            }
        }
        self.ghosts.retain(|icon| !stays(&icon.key, current));
    }
}

fn key_of(mark: &LightMark) -> Vec<u32> {
    mark.look.node.iter().map(|node| node.get()).collect()
}

fn tint_of(look: &LightLook) -> Color {
    let colour = look.color / look.color.max_element().max(f32::EPSILON);
    Color::rgb(colour.x, colour.y, colour.z)
}

fn glyph_of(kind: LightKind) -> MaterialSymbol {
    match kind {
        LightKind::Directional => MaterialSymbol::WB_SUNNY,
        LightKind::Point | LightKind::Sphere => MaterialSymbol::LIGHTBULB,
        LightKind::Spot => MaterialSymbol::HIGHLIGHT,
        LightKind::Rect | LightKind::Disc | LightKind::Tube => MaterialSymbol::WB_IRIDESCENT,
    }
}

impl LightGizmo {
    pub(crate) fn paint(&mut self, ctx: &mut PaintCtx<'_>, lights: &Lights<'_>) {
        let chosen = lights.chosen.map(|chosen| chosen.node);
        let current: Vec<Icon> = lights
            .marks
            .marks
            .iter()
            .filter(|mark| {
                mark.look.enabled || pickable(mark).is_some_and(|node| Some(node) == chosen)
            })
            .map(|mark| Icon {
                key: key_of(mark),
                mark: LightMark {
                    look: mark.look.clone(),
                    frame: self.shown_frame(mark),
                    holder: mark.holder,
                },
            })
            .collect();
        self.painted.settle(&current);
        let lens = lights.lens();
        let mut gone = Vec::new();
        ctx.clipped(lights.rect, |ctx| {
            for ghost in &self.painted.ghosts {
                let presence = ctx.progress(
                    ("light", ghost.key.clone()),
                    false,
                    motion::POP,
                    motion::POP_OUT,
                );
                match presence > 0.0 {
                    true => self.icon(ctx, &lens, ghost, presence, false),
                    false => gone.push(ghost.key.clone()),
                }
            }
            for icon in &current {
                let presence = ctx.progress(
                    ("light", icon.key.clone()),
                    true,
                    motion::POP,
                    motion::POP_OUT,
                );
                let is_chosen = pickable(&icon.mark).is_some_and(|node| Some(node) == chosen);
                let shown = ctx.animate_curve(
                    ("light-chosen", icon.key.clone()),
                    f32::from(u8::from(is_chosen)),
                    motion::COLOR,
                );
                if shown > SHOWN {
                    ctx.with_opacity(shown * presence, |ctx| shape(ctx, &lens, &icon.mark));
                }
                self.icon(ctx, &lens, icon, presence, is_chosen);
                if is_chosen && let Some(marked) = lights.chosen {
                    let rigs = Rigs::new(
                        lens,
                        &icon.mark.frame,
                        icon.mark.look.kind.is_aimed(),
                        icon.mark.turn(),
                    );
                    ctx.with_opacity(shown, |ctx| {
                        self.handles(ctx, lights.rect, &rigs, marked);
                    });
                }
            }
        });
        self.painted
            .ghosts
            .retain(|ghost| !gone.contains(&ghost.key));
        self.painted.shown = current;
    }

    fn icon(&self, ctx: &mut PaintCtx<'_>, lens: &Lens, icon: &Icon, presence: f32, chosen: bool) {
        let frame = icon.mark.frame;
        let Some(centre) = lens.project(frame.position) else {
            return;
        };
        let look = &icon.mark.look;
        let lit = pickable(&icon.mark).is_some_and(|node| self.lit_icon == Some(node));
        let size = ctx.animate_curve(
            ("light-icon", icon.key.clone()),
            match (chosen, lit) {
                (true, _) => ICON_CHOSEN,
                (false, true) => ICON_LIT,
                (false, false) => ICON,
            },
            motion::MORPH,
        );
        let tint = tint_of(look);
        let faded = match look.enabled {
            true => 1.0,
            false => 0.5,
        };
        ctx.popped(presence, centre, |ctx| {
            ctx.with_opacity(faded, |ctx| {
                if look.kind.is_aimed()
                    && !chosen
                    && let Some(tip) = lens.project(
                        frame.position + frame.toward * (TICK * lens.sideways(frame.position).2),
                    )
                {
                    line(ctx, centre, tip, TINT);
                }
                ctx.draw_quad(disc(centre, size + HALO).fill(Color::BLACK.scale_alpha(0.35)));
                ctx.draw_quad(
                    disc(centre, size)
                        .fill(tint.scale_alpha(0.9))
                        .stroke(OUTLINE, TINT),
                );
                let glyph = size * GLYPH;
                ctx.draw_icon_source(
                    Rect::from_center(centre, Size::new(glyph, glyph)),
                    &IconSource::from(glyph_of(look.kind)),
                    glyph,
                    Color::BLACK.scale_alpha(0.8),
                );
            });
        });
    }

    fn handles(&self, ctx: &mut PaintCtx<'_>, rect: Rect, rigs: &Rigs, marked: crate::Marked) {
        let lit = self.lit();
        if marked.movable {
            let part = match lit {
                Some(Grip::Move(part)) => Some(part),
                _ => None,
            };
            paint_rig(ctx, &rigs.moving, rect, part, Handles::ARROWS);
        }
        let Some(aiming) = rigs.aiming.filter(|_| marked.turnable) else {
            return;
        };
        for (axis, base) in AXIS_TINTS.into_iter().enumerate() {
            if !AIM_RINGS[axis] {
                continue;
            }
            let tint = match lit == Some(Grip::Turn(axis)) {
                true => base,
                false => base.scale_alpha(IDLE),
            };
            polyline(ctx, &aiming.lens, aiming.ring(axis), tint);
        }
        let (Some(origin), Some(knob)) = (
            aiming.lens.project(aiming.origin),
            rigs.knob().and_then(|knob| aiming.lens.project(knob)),
        ) else {
            return;
        };
        let lit = lit == Some(Grip::Aim);
        let tint = match lit {
            true => TINT,
            false => TINT.scale_alpha(IDLE),
        };
        line(ctx, origin, knob, tint);
        let size = match lit {
            true => KNOB_LIT,
            false => KNOB,
        };
        ctx.draw_quad(disc(knob, size + HALO).fill(Color::BLACK.scale_alpha(0.35)));
        ctx.draw_quad(disc(knob, size).fill(tint).stroke(OUTLINE, Color::WHITE));
    }
}

fn shape(ctx: &mut PaintCtx<'_>, lens: &Lens, mark: &LightMark) {
    let look = &mark.look;
    let frame = mark.frame;
    let position = frame.position;
    let toward = frame.toward;
    let across = frame.across;
    let up = toward.cross(across).normalize_or(Vec3::Y);
    let tint = TINT.scale_alpha(SHAPE);
    let faint = TINT.scale_alpha(SHAPE * 0.5);
    match look.kind {
        LightKind::Point => {
            ring(ctx, lens, position, lens.ahead(position), look.range, faint);
            ring(ctx, lens, position, Vec3::Y, look.range, faint);
        }
        LightKind::Sphere => {
            ring(ctx, lens, position, lens.ahead(position), look.radius, tint);
            ring(ctx, lens, position, lens.ahead(position), look.range, faint);
        }
        LightKind::Spot => {
            let length = look.range.min(CONE_SHOWN);
            let rim = position + toward * length;
            let reach = |angle: f32| length * angle.clamp(0.0, WIDEST_CONE).tan();
            ring(ctx, lens, rim, toward, reach(look.outer), tint);
            ring(ctx, lens, rim, toward, reach(look.inner), faint);
            let plane = basis(toward);
            for edge in 0..CONE_EDGES {
                let turn = std::f32::consts::TAU * edge as f32 / CONE_EDGES as f32;
                let edge = on_circle(rim, plane, reach(look.outer), turn);
                polyline(ctx, lens, [position, edge], tint);
            }
        }
        LightKind::Directional => {
            let (_, _, pixel) = lens.sideways(position);
            for offset in [Vec3::ZERO, across, -across, up, -up] {
                let start = position + offset * (RAY_SPREAD * pixel);
                polyline(
                    ctx,
                    lens,
                    [start, start + toward * (RAY * pixel)],
                    match offset == Vec3::ZERO {
                        true => tint,
                        false => faint,
                    },
                );
            }
        }
        LightKind::Rect => {
            let half_width = across * (look.width * 0.5);
            let half_height = up * (look.height * 0.5);
            let corners = [
                position - half_width - half_height,
                position + half_width - half_height,
                position + half_width + half_height,
                position - half_width + half_height,
                position - half_width - half_height,
            ];
            polyline(ctx, lens, corners, tint);
        }
        LightKind::Disc => ring(ctx, lens, position, toward, look.radius, tint),
        LightKind::Tube => {
            let half = across * (look.length * 0.5);
            polyline(ctx, lens, [position - half, position + half], tint);
            for end in [position - half, position + half] {
                ring(ctx, lens, end, lens.ahead(end), look.radius, tint);
            }
        }
    }
}
