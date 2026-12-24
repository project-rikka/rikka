use std::sync::Arc;

use glam::Vec3;
use modeler_session::{Ground, Layout, Operation, Session, Transform};
use modeler_view::{Backdrop, Shade, Workpiece};
use rikka_app::prelude::*;
use rikka_mesh_edit::{Element as Piece, FaceId, SelectAction};
use rikka_renderer_3d::ViewportConfig;
use rikka_rk3d::{Digest, Document, ElementRef, Scope, TextureSlot};
use rikka_sync::Mutex;
use rikka_ui::Action;
use rikka_viewport::{Viewport3d, viewport};

use crate::adjust;
use crate::command::UNWRAP_ALONE;
use crate::easel::Easel;
use crate::modeler::Modeler;
use crate::sheet::{SharedSheet, Sheet, Spread};
use crate::workspace::Workspace;

const DRESSING: &str = "modeler.dressing";
const INSET: f32 = 12.0;

/// What lies under the UV map and on the edited part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Under {
    #[default]
    Image,
    Checker,
    Grid,
}

/// What hangs there now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Hung {
    #[default]
    Grid,
    /// The picture under the brush.
    Painting,
    Checker,
    Image(Digest),
}

/// The UV map beside the model.
pub(crate) struct UvDesk {
    pub(crate) sheet: SharedSheet,
    viewport: Viewport3d,
    pub(crate) under: Under,
    pub(crate) shows_stretch: bool,
    hung: Hung,
    /// The material whose image is shown.
    material: Option<ElementRef>,
    /// The share of the width the model has.
    pub(crate) share: f32,
}

impl Default for UvDesk {
    fn default() -> UvDesk {
        let sheet: SharedSheet = Arc::new(Mutex::new(Sheet::default()));
        let viewport = Viewport3d::with_config(ViewportConfig::default().identity(false));
        viewport.set_scene(Spread::new(Arc::clone(&sheet)));
        UvDesk {
            sheet,
            viewport,
            under: Under::default(),
            shows_stretch: false,
            hung: Hung::default(),
            material: None,
            share: 0.5,
        }
    }
}

impl UvDesk {
    /// Hangs the picture up that is painted.
    pub(crate) fn hang_painting(&mut self, map: Workpiece, picture: Option<Arc<Backdrop>>) {
        let mut sheet = self.sheet.lock();
        sheet.lay(map);
        sheet.hang(picture);
        (self.hung, self.material) = (Hung::Painting, None);
    }
}

type Dressing = Option<(Hung, Option<Arc<Backdrop>>)>;

/// The picture to hang up, or none while the one that hangs is right.
fn dressing(
    document: &Document,
    under: Under,
    material: Option<&ElementRef>,
    hung: &Hung,
) -> Result<Dressing, String> {
    let slot = TextureSlot::BaseColor;
    let wanted = match (under, material) {
        (Under::Checker, _) => Hung::Checker,
        (Under::Image, Some(material)) => {
            Backdrop::digest(document, material, slot).map_or(Hung::Grid, Hung::Image)
        }
        (Under::Image, None) | (Under::Grid, _) => Hung::Grid,
    };
    if wanted == *hung {
        return Ok(None);
    }
    let backdrop = match (&wanted, material) {
        (Hung::Checker, _) => Some(Backdrop::checker()),
        (Hung::Image(_), Some(material)) => Backdrop::image(document, material, slot)?,
        _ => None,
    };
    Ok(Some((wanted, backdrop.map(Arc::new))))
}

/// The material of the first picked face, or of the first one.
fn shown_material(document: &Document, session: &Session) -> Option<ElementRef> {
    let mesh = session.mesh();
    let mut faces = mesh.faces();
    let picked = faces.find(|&face| mesh.is_face_selected(face));
    let face = picked.or_else(|| mesh.faces().next())?;
    let slot = usize::try_from(mesh.face_material(face)).ok()?;
    let place = session.place();
    let slots = &document.part(place)?.definition.materials;
    let material = &slots.get(slot)?.material;
    Some(material.resolved(&Scope::Part(place.clone())))
}

impl Modeler {
    /// Lays the UV map of the edited part out while the workspace is for it.
    pub(crate) fn lay_out(&mut self, uv: Option<String>) {
        let lays_out = self.workspace == Workspace::Uv;
        if let Some(editing) = &mut self.editing {
            editing.session.lay_out(lays_out, uv);
            if !lays_out {
                editing.ground = Ground::Model;
            }
        }
        self.redraw();
        self.dress();
    }

    pub(crate) fn layout(&self) -> Option<&Layout> {
        self.editing.as_ref()?.session.layout()
    }

    /// Shows the UV map as it is now.
    pub(crate) fn redraw_layout(&mut self) {
        let Some(editing) = &self.editing else {
            return;
        };
        let session = &editing.session;
        let stretches = self.uv.shows_stretch.then(|| session.stretches());
        let piece = session
            .layout()
            .map(|layout| Workpiece::flat(layout.mesh(), layout.pinned(), stretches.as_deref()));
        self.uv.sheet.lock().lay(piece.unwrap_or_default());
        let shown = self
            .document()
            .and_then(|document| shown_material(document, session));
        if self.workspace == Workspace::Uv && shown != self.uv.material {
            self.dress();
        }
    }

    /// Hangs up what is wanted under the UV map.
    pub(crate) fn dress(&mut self) {
        let (Some(document), Some(editing)) = (self.document().cloned(), &self.editing) else {
            return;
        };
        if self.workspace != Workspace::Uv {
            return;
        }
        let material = shown_material(&document, &editing.session);
        self.uv.material.clone_from(&material);
        let (under, hung) = (self.uv.under, self.uv.hung.clone());
        spawn_blocking_keyed(
            DRESSING,
            move || dressing(&document, under, material.as_ref(), &hung),
            |modeler: &mut Modeler, dressing: Result<Dressing, String>| match dressing {
                _ if modeler.workspace != Workspace::Uv => skip_view(),
                Ok(Some((hung, backdrop))) => {
                    modeler.uv.hung = hung;
                    modeler.uv.sheet.lock().hang(backdrop.clone());
                    let mut scene = modeler.scene.lock();
                    scene.dress(backdrop);
                    scene.shade(Shade::Lit);
                    drop(scene);
                    request_frame();
                }
                Ok(None) => skip_view(),
                Err(reason) => modeler.tell(tr!("modeler.refused", reason = reason.as_str())),
            },
        );
    }

    pub(crate) fn lie_on(&mut self, under: Under) {
        self.uv.under = under;
        self.dress();
    }

    pub(crate) fn toggle_stretch(&mut self) {
        self.uv.shows_stretch = !self.uv.shows_stretch;
        self.redraw();
    }

    /// Changes the picked part of the UV map around its middle.
    pub(crate) fn transform_layout(&mut self, change: impl FnOnce(&mut Transform)) {
        let middle = self
            .editing
            .as_ref()
            .and_then(|editing| editing.session.middle(Ground::Layout));
        let Some((pivot, _)) = middle else {
            return self.tell(tr!("modeler.nothing_picked"));
        };
        let mut transform = Transform::around(pivot);
        change(&mut transform);
        self.perform(Operation::Lay(modeler_session::Lay::Transform(transform)));
    }

    pub(crate) fn turn_layout(&mut self) {
        self.transform_layout(|transform| {
            transform.turn = glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        });
    }

    pub(crate) fn flip_layout(&mut self, axis: usize) {
        self.transform_layout(|transform| {
            transform.scale = Vec3::ONE;
            transform.scale[axis] = -1.0;
        });
    }

    /// Unwraps the whole part and finds the seams.
    fn unwrap_everything(&mut self) {
        self.select_in(Ground::Model, |mesh| mesh.select_all(SelectAction::Select));
        self.perform(UNWRAP_ALONE);
    }
}

/// Picks a whole island of the UV map, or lets it go.
pub(crate) fn pick_island(
    mesh: &mut rikka_mesh_edit::EditMesh,
    element: Option<Piece>,
    besides: bool,
) {
    let is_picked = element.is_some_and(|element| mesh.is_element_selected(element));
    if !besides {
        mesh.select_all(SelectAction::Deselect);
    }
    if let Some(element) = element {
        mesh.select_linked_pick(element, !(besides && is_picked), Default::default());
    }
}

/// Whether faces are picked that could be unwrapped.
pub(crate) fn has_faces(modeler: &Modeler) -> bool {
    modeler.mesh().is_some_and(|mesh| {
        let mut faces = mesh.faces();
        faces.any(|face: FaceId| mesh.is_face_selected(face))
    })
}

/// The offer to make a UV map where there is none.
fn unmapped(unwrap: fn(&mut Modeler)) -> Element {
    status_page(MaterialSymbol::TEXTURE, tr!("modeler.uv.none"))
        .action(
            button(text(tr!("modeler.uv.unwrap_alone")))
                .primary()
                .on_press(unwrap),
        )
        .position(0.0, 0.0)
        .fill()
        .any()
}

/// The UV map with its tools.
pub(crate) fn pane(modeler: &Modeler) -> impl View {
    let editing = modeler.editing.as_ref();
    if editing.is_none() && !modeler.paints() {
        return container(spacer()).fill().any();
    }
    let here = editing.filter(|editing| editing.ground == Ground::Layout);
    let easel = Easel {
        seen: Arc::clone(&modeler.uv.sheet),
        is_first: false,
        gizmo: modeler.gizmo(Ground::Layout),
        marquee: here.and_then(|editing| editing.marquee),
        brush: modeler.tip(Ground::Layout),
        edits: true,
        is_moving: modeler.is_moving(),
        on_point: Action::new(|modeler: &mut Modeler, pointing| {
            modeler.point(Ground::Layout, pointing);
        }),
    };
    let mut layers = vec![
        container(viewport(&modeler.uv.viewport).fill())
            .background(palette().background)
            .fill()
            .any(),
        Element::new(easel).position(0.0, 0.0).fill().any(),
    ];
    if modeler.paints() {
        layers.extend(
            modeler
                .lacks_uv()
                .then(|| unmapped(Modeler::unwrap_painted)),
        );
    } else if modeler.layout().is_none() {
        layers.push(unmapped(Modeler::unwrap_everything));
    }
    layers.extend(
        adjust::card(modeler, Ground::Layout)
            .map(|card| card.pinned(Pin::BottomStart, INSET, INSET)),
    );
    layers.extend(
        adjust::readout(modeler, Ground::Layout)
            .map(|told| told.pinned(Pin::BottomStart, INSET, INSET)),
    );
    layers.extend(adjust::running(modeler).map(|told| told.pinned(Pin::BottomStart, INSET, INSET)));
    column_of(layers).fill().any()
}
