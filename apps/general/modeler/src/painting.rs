use std::sync::Arc;

use glam::{Vec2, Vec3};
use modeler_edit::{Layer, layers};
use modeler_paint::{Brush, Mode, Spot, Surface, Trail};
use modeler_session::Ground;
use modeler_view::{Piece, Shade, Workpiece};
use modeler_workshop::{Line, Made, Standing, Ticket};
use rikka_app::prelude::*;
use rikka_rk3d::{Document, ElementRef, Key as Name, PartRef, Scope, TextureSlot};
use rikka_spatial::View as Projection;
use serde_json::json;

use crate::atelier::{self, Atelier, Commission, Hung, Order};
use crate::easel::Pointing;
use crate::modeler::{Modeler, Until};
use crate::tip::{Tip, ring, spot};
use crate::tool::Tool;
use crate::workspace::Workspace;

const FINER: f32 = 1.12;
const SMALLEST: f32 = 0.0005;
const LARGEST: f32 = 0.5;
/// How far dabs may lie apart on the screen, as a share of the brush's radius.
const STEP: f32 = 0.12;
const LEAST_STEP: f32 = 0.5;

/// A stroke that follows the pointer.
#[derive(Clone, Debug)]
struct Stroke {
    ground: Ground,
    trail: Trail,
    radius: f32,
    /// How far apart dabs lie on the screen.
    step: f32,
}

/// A painting under the person's hands.
pub(crate) struct Painting {
    pub(crate) material: ElementRef,
    pub(crate) slot: TextureSlot,
    /// The layer that strokes go to.
    drawn: Option<Name>,
    pub(crate) surface: Option<Arc<Surface>>,
    mark: Arc<()>,
    /// The versions that are painted on and that strokes go into.
    line: Line,
    /// Strokes the painter has not handed over yet.
    unfinished: u32,
    stroke: Option<Stroke>,
    held: Option<Held>,
    at: Vec2,
    size: Vec2,
    ground: Ground,
}

/// Orders for a layer that is being made.
struct Held {
    layer: Name,
    orders: Vec<Order>,
}

impl Painting {
    /// Whether the model holds every stroke.
    pub(crate) fn is_settled(&self) -> bool {
        self.stroke.is_none()
            && self.held.is_none()
            && self.unfinished == 0
            && !self.line.is_waiting()
    }
}

/// How the person paints.
pub(crate) struct PaintDesk {
    pub(crate) brush: Brush,
    pub(crate) other_color: Vec3,
    /// The layer chosen in the list.
    pub(crate) layer: Option<Name>,
    material: Option<ElementRef>,
    pub(crate) shade: Shade,
    pub(crate) painting: Option<Painting>,
    atelier: Option<Atelier>,
}

impl Default for PaintDesk {
    fn default() -> PaintDesk {
        PaintDesk {
            brush: Brush::default(),
            other_color: Vec3::ONE,
            layer: None,
            material: None,
            shade: Shade::default(),
            painting: None,
            atelier: None,
        }
    }
}

/// The materials of a part, each once.
pub(crate) fn materials(document: &Document, place: &PartRef) -> Vec<ElementRef> {
    let home = Scope::Part(place.clone());
    let slots = document.part(place).into_iter();
    let mut found = Vec::new();
    for slot in slots.flat_map(|part| &part.definition.materials) {
        let material = slot.material.resolved(&home);
        if !found.contains(&material) {
            found.push(material);
        }
    }
    found
}

/// The layers of a picture from the bottom up.
pub(crate) fn stack(document: &Document, name: &ElementRef, slot: TextureSlot) -> Vec<Layer> {
    let paint = document
        .material(name)
        .and_then(|material| material.paint.as_deref());
    paint.map(|paint| layers(paint, slot)).unwrap_or_default()
}

fn is_alike(one: &Document, other: &Document, name: &ElementRef) -> bool {
    let shape = |document: &Document| -> Vec<_> {
        document
            .parts_showing(name)
            .map(|(place, part)| {
                let mesh = &part.mesh;
                let uvs: Vec<_> = mesh.uv_maps.iter().map(|map| map.values.digest()).collect();
                (place, mesh.positions.digest(), mesh.corners.digest(), uvs)
            })
            .collect()
    };
    let images = |document: &Document| -> Vec<_> {
        let images = document.material(name).map(|material| material.images());
        let images = images.unwrap_or_default().into_iter();
        images
            .map(|image| {
                let held = document.image(&image.resolved(&name.scope))?;
                Some(held.bytes.clone())
            })
            .collect()
    };
    one.material(name) == other.material(name)
        && shape(one) == shape(other)
        && images(one) == images(other)
}

impl Modeler {
    pub(crate) fn is_painting_of(&self, mark: &Arc<()>) -> bool {
        let painting = self.paint.painting.as_ref();
        painting.is_some_and(|painting| Arc::ptr_eq(&painting.mark, mark))
    }

    /// The part that is painted.
    pub(crate) fn painted_part(&self) -> Option<PartRef> {
        let document = self.document()?;
        let first = || document.parts().next().map(|(place, _)| place);
        self.chosen.clone().or_else(first)
    }

    /// The layer strokes go to: the chosen one when it is drawn by hand, or else the topmost
    /// drawing unless something else is chosen.
    fn drawing_layer(&self, document: &Document, material: &ElementRef) -> Option<Name> {
        let stack = stack(document, material, TextureSlot::BaseColor);
        let chosen = self.paint.layer.as_ref();
        let chosen = chosen.and_then(|key| stack.iter().find(|layer| layer.key == *key));
        match chosen {
            Some(layer) => layer.drawing().map(|_| layer.key.clone()),
            None => {
                let drawn = stack.iter().rev().find(|layer| layer.drawing().is_some());
                drawn.map(|layer| layer.key.clone())
            }
        }
    }

    /// Gets the painting of the chosen part ready. A stroke under way goes on.
    pub(crate) fn put_painting_up(&mut self) {
        if self.lacks_uv() {
            return self.leave_painting();
        }
        let (Some(document), Some(place)) = (self.document().cloned(), self.painted_part()) else {
            return self.leave_painting();
        };
        let known = materials(&document, &place);
        let wanted = self.paint.material.clone();
        let wanted = wanted.filter(|material| known.contains(material));
        let Some(material) = wanted.or_else(|| known.first().cloned()) else {
            self.tell(tr!("modeler.paint.no_material"));
            return self.leave_painting();
        };
        self.chosen = Some(place);
        if self.paint.atelier.is_none() {
            match Atelier::open(self.sender.clone()) {
                Ok(atelier) => self.paint.atelier = Some(atelier),
                Err(error) => {
                    let reason = error.to_string();
                    self.tell(tr!("modeler.refused", reason = reason.as_str()));
                    return self.leave_painting();
                }
            }
        }
        let slot = TextureSlot::BaseColor;
        let held = document.material(&material);
        let uv = held.and_then(|held| match &held.paint {
            Some(paint) => paint.uv.clone(),
            None => held.textures.get(&slot)?.uv.clone(),
        });
        let layer = self.drawing_layer(&document, &material);
        if layer.is_some() {
            self.paint.layer.clone_from(&layer);
        }
        let mark = Arc::new(());
        let before = self.paint.painting.take();
        let (at, size, ground) = match &before {
            Some(before) => (before.at, before.size, before.ground),
            None => (Vec2::ZERO, Vec2::ONE, Ground::Model),
        };
        let before = before.filter(|before| before.material == material);
        let (surface, stroke) = before
            .map(|before| (before.surface, before.stroke))
            .unwrap_or_default();
        self.paint.material = Some(material.clone());
        self.paint.painting = Some(Painting {
            material: material.clone(),
            slot,
            drawn: layer.clone(),
            surface,
            mark: Arc::clone(&mark),
            line: Line::new(Arc::clone(&document)),
            unfinished: 0,
            stroke,
            held: None,
            at,
            size,
            ground,
        });
        self.send(Order::PutUp(Commission {
            document,
            material,
            uv,
            slot,
            layer,
            mark,
        }));
    }

    fn send(&self, order: Order) {
        if let Some(atelier) = &self.paint.atelier {
            atelier.order(order);
        }
    }

    /// Orders something of the painter, once the layer it is for is there.
    fn paint_with(&mut self, order: Order) {
        let Some(painting) = &mut self.paint.painting else {
            return;
        };
        match &mut painting.held {
            Some(held) => held.orders.push(order),
            None => {
                painting.unfinished += u32::from(order.makes_stroke());
                self.send(order);
            }
        }
    }

    pub(crate) fn leave_painting(&mut self) {
        self.paint.painting = None;
        self.send(Order::TakeDown);
        self.scene.lock().edit(None);
        self.uv.sheet.lock().lay(Workpiece::default());
        self.stage();
        self.resume();
    }

    pub(crate) fn hang_painting(&mut self, hung: Hung) {
        if let Some(painting) = &mut self.paint.painting {
            painting.surface = Some(hung.surface);
        }
        {
            let mut scene = self.scene.lock();
            scene.edit(Some(hung.body));
            scene.dress(hung.picture.clone());
            scene.shade(self.paint.shade);
        }
        self.uv.hang_painting(hung.map, hung.picture);
        self.stage();
    }

    pub(crate) fn touch_up(&mut self, pieces: &[Arc<Piece>]) {
        self.scene.lock().redraw(pieces);
        self.uv.sheet.lock().redraw(pieces);
        request_frame();
        skip_view();
    }

    /// Follows what the document became, once no stroke is on its way there.
    pub(crate) fn follow_painting(&mut self) {
        let Some(document) = self.document().cloned() else {
            return;
        };
        let Some(painting) = &mut self.paint.painting else {
            if self.paints() && !self.lacks_uv() {
                self.put_painting_up();
            }
            return;
        };
        if let Some(held) = &painting.held {
            let stack = stack(&document, &painting.material, painting.slot);
            if stack.iter().any(|layer| layer.key == held.layer) {
                self.hand_over_held();
            }
            return;
        }
        if !painting.is_settled() {
            return;
        }
        let held = painting.line.held();
        match held.is_some_and(|held| is_alike(held, &document, &painting.material)) {
            true => painting.line.follow(document),
            false => self.put_painting_up(),
        }
    }

    /// Strokes are on their way into the model, so that the stage can wait for the answer.
    pub(crate) fn awaits_strokes(&self) -> bool {
        let painting = self.paint.painting.as_ref();
        painting.is_some_and(|painting| painting.line.is_waiting())
    }

    /// Goes on after a stroke that is over.
    fn go_on_painting(&mut self) {
        self.follow_painting();
        self.resume();
    }

    /// Hands a stroke in that the painter has finished, or hears that one changed nothing.
    pub(crate) fn take_stroke(&mut self, mark: &Arc<()>, stroke: Option<atelier::Stroke>) {
        let painting = self.paint.painting.as_mut();
        let Some(painting) = painting.filter(|one| Arc::ptr_eq(&one.mark, mark)) else {
            return;
        };
        painting.unfinished = painting.unfinished.saturating_sub(1);
        let Some(atelier::Stroke { tool, sheet }) = stroke else {
            return self.go_on_painting();
        };
        let (base, ticket) = painting.line.hand_in();
        self.change(
            &tool.name(),
            base,
            None,
            move |document| sheet.put_into(document),
            move |modeler, made| modeler.painted(&ticket, &made),
        );
    }

    fn painted(&mut self, ticket: &Ticket, made: &Result<Made, String>) {
        if let Err(reason) = made {
            self.tell(tr!("modeler.refused", reason = reason.as_str()));
        }
        let document = self.document().cloned();
        if let (Some(document), Some(painting)) = (document, &mut self.paint.painting) {
            match painting.line.settle(ticket, made) {
                Standing::Waiting => {}
                Standing::Level => painting.line.follow(document),
                Standing::Apart => self.stage(),
            }
        }
        self.go_on_painting();
    }

    /// Makes an empty layer to draw on, above the chosen one.
    pub(crate) fn add_drawing(&mut self) {
        self.new_drawing();
    }

    fn new_drawing(&mut self) -> Option<Name> {
        let document = self.document().cloned()?;
        let painting = self.paint.painting.as_ref()?;
        let material = painting.material.clone();
        let stack = stack(&document, &material, painting.slot);
        let nodes = document
            .material(&material)
            .and_then(|held| held.paint.as_ref());
        let is_free = |key: &str| {
            nodes.is_none_or(|paint| paint.nodes.keys().all(|known| known.as_str() != key))
        };
        let number = (1..).find(|number| is_free(&format!("drawing-{number}")));
        let key = Name::new(format!("drawing-{}", number.unwrap_or(1))).ok()?;
        let count = stack
            .iter()
            .filter(|layer| layer.drawing().is_some())
            .count()
            + 1;
        let label = tr!("modeler.paint.drawing", number = count);
        let mut fields = json!({
            "material": material,
            "layer": key,
            "name": label.as_str(),
            "content": { "kind": "drawing" },
        });
        let chosen = self.paint.layer.as_ref();
        if let Some(above) = chosen.filter(|key| stack.iter().any(|layer| layer.key == **key)) {
            fields["above"] = json!(above);
        }
        self.paint.layer = Some(key.clone());
        self.step_then(
            &tr!("modeler.paint.add"),
            "paint.layer",
            fields,
            |modeler, _| {
                if let Some(painting) = &mut modeler.paint.painting
                    && painting.held.take().is_some()
                {
                    painting.stroke = None;
                }
                modeler.go_on_painting();
            },
        );
        Some(key)
    }

    /// Changes something about a layer.
    pub(crate) fn set_layer(&mut self, layer: &Name, field: &str, value: serde_json::Value) {
        let Some(painting) = &self.paint.painting else {
            return;
        };
        let mut fields = json!({ "material": painting.material, "layer": layer });
        fields[field] = value;
        self.step(&tr!("modeler.paint.changed"), "paint.layer", fields);
    }

    pub(crate) fn remove_layer(&mut self) {
        let (Some(painting), Some(layer)) = (&self.paint.painting, self.paint.layer.take()) else {
            return;
        };
        let fields = json!({ "material": painting.material, "layer": layer });
        self.step(&tr!("modeler.paint.remove"), "paint.remove", fields);
    }

    pub(crate) fn choose_layer(&mut self, layer: Name) {
        self.once(Until::Painted, move |modeler| {
            modeler.paint.layer = Some(layer);
            modeler.put_painting_up();
        });
    }

    pub(crate) fn choose_material(&mut self, material: ElementRef) {
        self.once(Until::Painted, move |modeler| {
            (modeler.paint.material, modeler.paint.layer) = (Some(material), None);
            modeler.put_painting_up();
        });
    }

    /// Paints another part.
    pub(crate) fn choose_painted(&mut self, place: PartRef) {
        self.once(Until::Painted, move |modeler| {
            modeler.chosen = Some(place);
            (modeler.paint.material, modeler.paint.layer) = (None, None);
            modeler.put_painting_up();
        });
    }

    pub(crate) fn toggle_shade(&mut self) {
        self.paint.shade = match self.paint.shade {
            Shade::Lit => Shade::Plain,
            Shade::Plain => Shade::Lit,
        };
        self.scene.lock().shade(self.paint.shade);
    }

    pub(crate) fn take_color(&mut self, color: Vec3) {
        self.paint.brush.color = color;
    }

    pub(crate) fn swap_colors(&mut self) {
        std::mem::swap(&mut self.paint.brush.color, &mut self.paint.other_color);
    }

    pub(crate) fn resize_brush(&mut self, larger: bool) {
        let factor = if larger { FINER } else { 1.0 / FINER };
        let radius = &mut self.paint.brush.radius;
        *radius = (*radius * factor).clamp(SMALLEST, LARGEST);
    }

    /// Whether strokes have somewhere to go, and why not.
    fn may_paint(&self) -> Result<bool, Label> {
        let (Some(document), Some(painting)) = (self.document(), &self.paint.painting) else {
            return Err(tr!("modeler.empty"));
        };
        let Some(drawn) = &painting.drawn else {
            return Ok(false);
        };
        let stack = stack(document, &painting.material, painting.slot);
        match stack.iter().find(|layer| layer.key == *drawn) {
            Some(layer) if layer.hidden => Err(tr!("modeler.paint.hidden")),
            Some(_) => Ok(true),
            None => Ok(false),
        }
    }

    /// Sees that there is a layer for the next orders.
    fn prepare_layer(&mut self) -> bool {
        match self.may_paint() {
            Ok(true) => true,
            Ok(false) => {
                let painting = self.paint.painting.as_ref();
                if painting.is_some_and(|painting| painting.held.is_some()) {
                    return true;
                }
                let layer = self.new_drawing();
                let painting = self.paint.painting.as_mut();
                let (Some(layer), Some(painting)) = (layer, painting) else {
                    return false;
                };
                let orders = Vec::new();
                painting.held = Some(Held { layer, orders });
                true
            }
            Err(reason) => {
                self.tell(reason);
                false
            }
        }
    }

    /// Puts the painting up with the layer that was made for a stroke, and hands over what waited
    /// for it.
    fn hand_over_held(&mut self) {
        let held = self.paint.painting.as_mut().and_then(|one| one.held.take());
        self.put_painting_up();
        for order in held.into_iter().flat_map(|held| held.orders) {
            self.paint_with(order);
        }
    }

    fn spot_at(&self, ground: Ground, at: Vec2, size: Vec2) -> Option<(Spot, Projection)> {
        let surface = self.paint.painting.as_ref()?.surface.as_ref()?;
        let view = self.view(ground, size)?;
        Some((spot(ground, surface, &view, at)?, view))
    }

    pub(crate) fn pick_color_here(&mut self) {
        let Some(painting) = &self.paint.painting else {
            return;
        };
        if let Some((spot, _)) = self.spot_at(painting.ground, painting.at, painting.size) {
            self.paint_with(Order::Pick(spot));
        }
    }

    pub(crate) fn fill_everything(&mut self) {
        if self.prepare_layer() {
            self.paint_with(Order::Fill(self.paint.brush, None));
        }
    }

    pub(crate) fn point_brush(&mut self, ground: Ground, pointing: Pointing) {
        match pointing {
            Pointing::Move { at, size, path, .. } => {
                if let Some(painting) = &mut self.paint.painting {
                    (painting.at, painting.size, painting.ground) = (at, size, ground);
                    self.draw_on(ground, size, &path);
                }
                skip_view();
            }
            Pointing::Press {
                at,
                size,
                pressure,
                is_eraser,
                ..
            } => self.begin_stroke(ground, at, size, pressure, is_eraser),
            Pointing::Release { .. } => self.end_stroke(),
            Pointing::Cancel => {
                let painting = self.paint.painting.as_mut();
                if painting.is_some_and(|painting| painting.stroke.take().is_some()) {
                    self.paint_with(Order::Cancel);
                    self.go_on_painting();
                }
            }
            Pointing::Key(..) | Pointing::Step(_) => {}
        }
    }

    fn begin_stroke(&mut self, ground: Ground, at: Vec2, size: Vec2, pressure: f32, erases: bool) {
        let spot = self.spot_at(ground, at, size).map(|(spot, _)| spot);
        if let (Tool::Picker, Some(spot)) = (self.tool, spot) {
            return self.paint_with(Order::Pick(spot));
        }
        let needs_spot = matches!(self.tool, Tool::Picker | Tool::Fill);
        if (needs_spot && spot.is_none()) || !self.prepare_layer() {
            return;
        }
        if self.tool == Tool::Fill {
            return self.paint_with(Order::Fill(self.paint.brush, spot));
        }
        let brush = Brush {
            mode: match erases || self.tool == Tool::Eraser {
                true => Mode::Erase,
                false => Mode::Paint,
            },
            is_mirrored: self.habits.is_mirrored,
            ..self.paint.brush
        };
        let Some(painting) = &mut self.paint.painting else {
            return;
        };
        painting.stroke = Some(Stroke {
            ground,
            trail: Trail::default(),
            radius: brush.radius,
            step: LEAST_STEP,
        });
        self.paint_with(Order::Begin(brush));
        self.draw_on(ground, size, &[(at, pressure)]);
    }

    /// How far apart dabs may lie on the screen where a stroke is now, or none off the surface.
    fn step_at(&self, ground: Ground, at: Vec2, size: Vec2, radius: f32) -> Option<f32> {
        let surface = self.paint.painting.as_ref()?.surface.as_ref()?;
        let (spot, view) = self.spot_at(ground, at, size)?;
        let outline = ring(ground, surface, &view, &spot, radius);
        let middle = outline.iter().sum::<Vec2>() / outline.len().max(1) as f32;
        let reach = outline.iter().map(|one| one.distance(middle));
        Some((reach.fold(0.0, f32::max) * STEP).max(LEAST_STEP))
    }

    fn dabs(&self, ground: Ground, size: Vec2, places: &[(Vec2, f32)]) -> Vec<(Spot, f32)> {
        let painting = self.paint.painting.as_ref();
        let surface = painting.and_then(|painting| painting.surface.as_ref());
        let (Some(surface), Some(view)) = (surface, self.view(ground, size)) else {
            return Vec::new();
        };
        let spots = places
            .iter()
            .filter_map(|(at, pressure)| Some((spot(ground, surface, &view, *at)?, *pressure)));
        spots.collect()
    }

    fn draw_on(&mut self, ground: Ground, size: Vec2, path: &[(Vec2, f32)]) {
        let painting = self.paint.painting.as_ref();
        let stroke = painting.and_then(|painting| painting.stroke.as_ref());
        let Some(radius) = stroke
            .filter(|stroke| stroke.ground == ground)
            .map(|stroke| stroke.radius)
        else {
            return;
        };
        let last = path.last().map(|(at, _)| *at);
        let step = last.and_then(|at| self.step_at(ground, at, size, radius));
        let painting = self.paint.painting.as_mut();
        let Some(stroke) = painting.and_then(|painting| painting.stroke.as_mut()) else {
            return;
        };
        stroke.step = step.unwrap_or(stroke.step);
        let mut places = Vec::new();
        for (at, pressure) in path {
            places.extend(stroke.trail.go(*at, *pressure, stroke.step));
        }
        let dabs = self.dabs(ground, size, &places);
        if !dabs.is_empty() {
            self.paint_with(Order::Dab(dabs));
        }
    }

    fn end_stroke(&mut self) {
        let Some(painting) = &mut self.paint.painting else {
            return;
        };
        let Some(mut stroke) = painting.stroke.take() else {
            return;
        };
        let size = painting.size;
        let rest = stroke.trail.end(stroke.step);
        let dabs = self.dabs(stroke.ground, size, &rest);
        if !dabs.is_empty() {
            self.paint_with(Order::Dab(dabs));
        }
        self.paint_with(Order::Finish);
    }

    /// Lays the painted part out, for one without a UV map.
    pub(crate) fn unwrap_painted(&mut self) {
        if let Some(place) = self.painted_part() {
            let fields = json!({ "part": place });
            self.step(&tr!("modeler.uv.unwrap"), "uv.unwrap", fields);
        }
    }

    /// Whether the part has nothing to paint through.
    pub(crate) fn lacks_uv(&self) -> bool {
        let (Some(document), Some(place)) = (self.document(), self.painted_part()) else {
            return false;
        };
        document
            .part(&place)
            .is_some_and(|part| part.mesh.uv_maps.is_empty())
    }

    /// The brush as it shows over a surface.
    pub(crate) fn tip(&self, ground: Ground) -> Option<Tip> {
        let is_brush = matches!(self.tool, Tool::Brush | Tool::Eraser);
        let painting = self.paint.painting.as_ref().filter(|_| is_brush)?;
        Some(Tip {
            surface: Arc::clone(painting.surface.as_ref()?),
            ground,
            radius: self.paint.brush.radius,
        })
    }

    pub(crate) fn paints(&self) -> bool {
        self.workspace == Workspace::Paint
    }
}
