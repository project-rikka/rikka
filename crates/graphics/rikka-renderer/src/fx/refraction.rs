use rikka_types::{Lens, LensBevel, Rect, RectParts, RoundedRect, Size};

use crate::fx::body::{Body, Framed};
use crate::fx::joined::Joined;
use crate::fx::sides::Sides;

const FIXED_POINT: f32 = 2048.0;

const ENDLESS: f32 = 16384.0;

const FORM_LONE: u32 = 0;

const FORM_RING: u32 = 1;

const FORM_JOINED: u32 = 2;

const FORM_FRAMED: u32 = 4;

const FORM_SIDE_SHIFT: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LensPush {
    bevel: f32,
    depth: f32,
    ior_dispersion: u32,
    adapt_vibrancy: u32,
    highlight_rim: u32,
    cove: [f32; 3],
    host: [f32; 4],
    radii: [f32; 4],
    limb: [f32; 3],
    form: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Refraction {
    lens: Lens,
    shape: RoundedRect,
    body: Body,
    bevel: LensBevel,
}

impl Refraction {
    pub(crate) fn new(lens: Lens, shape: RoundedRect, body: Body) -> Refraction {
        let size = match (body.framed, body.joined) {
            (Some(framed), _) => Size::new(framed.thickness() * 2.0, framed.thickness() * 2.0),
            (None, Some(joined)) => joined.slenderest(),
            (None, None) => shape.rect.size,
        };
        Refraction {
            lens,
            shape: RoundedRect::new(shape.rect, shape.radii.clamp_for_size(shape.rect.size)),
            body,
            bevel: lens.bevel_for(size),
        }
    }

    pub(crate) fn bends(&self) -> bool {
        self.lens.refracts()
    }

    pub(crate) fn region(&self, softened: f32) -> Rect {
        self.body
            .inward(self.shape.rect, softened + self.bevel.displacement)
    }

    pub(crate) fn rim(&self) -> Option<Rim> {
        let LensBevel {
            width,
            displacement,
            ..
        } = self.bevel;
        if displacement <= 0.0 {
            return None;
        }
        let corner = (self.shape.radii.max() * RoundedRect::CORNER_REACH).max(width);
        let core = self.shape.rect.inflate(-(width.max(displacement) + corner));
        Some(Rim {
            core: (!core.is_empty()).then_some(core),
            displacement,
        })
    }

    pub(crate) fn push(&self, viewport: Rect) -> LensPush {
        let (lens, bevel) = (self.lens, self.bevel);
        let outline = match (self.body.joined, self.body.framed) {
            (Some(joined), framed) => {
                Outline::joined(&joined, framed, viewport, self.overhang(joined.host()))
            }
            (None, Some(framed)) => Outline::framed(&framed),
            (None, None) => Outline::lone(self.shape, viewport, self.overhang(self.shape)),
        };
        LensPush {
            bevel: bevel.width,
            depth: bevel.depth,
            ior_dispersion: packed(lens.ior(), lens.dispersion()),
            adapt_vibrancy: packed(lens.adapt(), lens.vibrancy()),
            highlight_rim: packed(lens.highlight(), lens.rim()),
            cove: outline.cove,
            host: edges(outline.host),
            radii: outline.radii,
            limb: outline.limb,
            form: outline.form,
        }
    }

    fn overhang(&self, shape: RoundedRect) -> f32 {
        self.bevel.width + self.lens.rim() + shape.radii.max() * RoundedRect::CORNER_REACH + 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rim {
    core: Option<Rect>,
    displacement: f32,
}

impl Rim {
    pub(crate) fn showing(&self, seen: Rect, into: &mut Vec<Rect>) {
        let parts = match self.core {
            Some(core) => seen.subtract_parts(&core),
            None => RectParts::whole(seen),
        };
        into.extend(
            parts
                .as_slice()
                .iter()
                .map(|part| part.inflate(self.displacement)),
        );
    }
}

struct Outline {
    host: Rect,
    radii: [f32; 4],
    limb: [f32; 3],
    cove: [f32; 3],
    form: u32,
}

impl Outline {
    fn framed(framed: &Framed) -> Outline {
        Outline {
            host: framed.opening(),
            radii: [framed.radius(); 4],
            limb: [0.0; 3],
            cove: [0.0; 3],
            form: FORM_RING,
        }
    }

    fn lone(shape: RoundedRect, viewport: Rect, overhang: f32) -> Outline {
        Outline {
            host: Sides::docked(shape.rect, viewport).stretch(shape.rect, overhang),
            radii: shape.radii.to_array(),
            limb: [0.0; 3],
            cove: [0.0; 3],
            form: FORM_LONE,
        }
    }

    fn joined(joined: &Joined, framed: Option<Framed>, viewport: Rect, overhang: f32) -> Outline {
        let (host, limb) = (joined.canonical_host(), joined.canonical_limb());
        let viewport = joined.canonical_rect(viewport);
        let docked = Sides::docked(host.rect, viewport);
        let hung = docked.stretch(host.rect, overhang);
        let span = match docked == Sides::default() {
            true => limb.rect,
            false => Sides::touching(limb.rect, viewport).stretch(limb.rect, overhang),
        };
        let form = FORM_JOINED | joined.side_code() << FORM_SIDE_SHIFT;
        let (cove, form) = match framed {
            Some(framed) => {
                let opening = joined.canonical_rect(framed.opening());
                (
                    [opening.min_x(), opening.max_x(), framed.radius()],
                    form | FORM_FRAMED,
                )
            }
            None => ([hung.min_x() - ENDLESS, hung.max_x() + ENDLESS, 0.0], form),
        };
        Outline {
            cove,
            host: Rect::new(
                hung.min_x(),
                hung.min_y(),
                hung.width(),
                host.rect.max_y() - hung.min_y(),
            ),
            radii: [
                host.radii.top_left,
                host.radii.top_right,
                limb.radii.bottom_right,
                limb.radii.bottom_left,
            ],
            limb: [span.min_x(), span.max_x(), limb.rect.height()],
            form,
        }
    }
}

fn packed(low: f32, high: f32) -> u32 {
    let fixed = |value: f32| {
        (value * FIXED_POINT)
            .round()
            .clamp(0.0, f32::from(u16::MAX)) as u32
    };
    fixed(low) | fixed(high) << 16
}

fn edges(rect: Rect) -> [f32; 4] {
    [rect.x(), rect.y(), rect.width(), rect.height()]
}
