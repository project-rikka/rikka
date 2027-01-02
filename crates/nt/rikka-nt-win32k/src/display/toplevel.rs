use std::collections::HashMap;

use rikka_blur::{BlurredSurface, CastingSurface};
use rikka_nt_measures::levels::{Leaf, Level, levels};
use rikka_types::RoundedRect;
use rikka_wayland_client::rikka_caption_v1::{Buttons, RikkaCaptionV1};
use rikka_wayland_client::rikka_placement_v1::RikkaPlacementV1;
use rikka_wayland_client::wl_buffer::WlBuffer;
use rikka_wayland_client::wl_surface::WlSurface;
use rikka_wayland_client::wp_viewport::WpViewport;
use rikka_wayland_client::xdg_popup::XdgPopup;
use rikka_wayland_client::xdg_positioner::{Anchor, ConstraintAdjustment, Gravity};
use rikka_wayland_client::xdg_surface::XdgSurface;
use rikka_wayland_client::xdg_toplevel::XdgToplevel;
use rikka_wayland_client::zxdg_toplevel_decoration_v1::{Mode, ZxdgToplevelDecorationV1};

use super::buffers::Buffers;
use super::floating::Float;
use super::panes::Pane;
use super::pictures::Wall;
use super::seat::upload;
use super::stretch::Stretch;
use super::worker::{Error, Globals};
use super::{Arrangement, Contents, Floating, Part, PlacedLayer};
use crate::geometry::{Point, Rect, Region};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Asked {
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) is_maximized: bool,
    pub(super) is_fullscreen: bool,
    pub(super) is_resized: bool,
    pub(super) is_active: bool,
}

impl Asked {
    pub(super) fn is_exact(&self) -> bool {
        self.is_maximized || self.is_fullscreen || self.is_resized
    }
}

#[derive(Debug, Default)]
pub(super) struct Place {
    pub(super) parent: Option<XdgToplevel>,
    pub(super) position: Option<Point>,
}

#[derive(Debug)]
pub(super) struct Placement {
    placed: RikkaPlacementV1,
    serial: u32,
    told: Option<Point>,
}

impl Placement {
    fn new(globals: &Globals, toplevel: &XdgToplevel, window: u32) -> Option<Self> {
        let placements = globals.placements.as_ref()?;
        Some(Self {
            placed: placements.get_placement(toplevel).with_key(window),
            serial: 0,
            told: None,
        })
    }
}

#[derive(Debug)]
pub(super) enum Shell {
    Toplevel {
        xdg: XdgSurface,
        toplevel: XdgToplevel,
        decoration: Option<ZxdgToplevelDecorationV1>,
        caption: Option<RikkaCaptionV1>,
        placement: Option<Placement>,
    },
    Popup {
        xdg: XdgSurface,
        popup: XdgPopup,
        parent: Option<XdgSurface>,
    },
    Floating(Float),
}

impl Shell {
    fn stand(&mut self, place: &Place, stretch: Stretch) {
        let Self::Toplevel {
            toplevel,
            placement,
            ..
        } = self
        else {
            return;
        };
        toplevel.set_parent(place.parent.as_ref());
        if let (Some(placement), Some(position)) = (placement, place.position) {
            let position = stretch.point(position);
            if placement.told.replace(position) != Some(position) {
                placement.serial = placement.serial.wrapping_add(1);
                placement
                    .placed
                    .set_position(placement.serial, position.x, position.y);
            }
        }
    }
}

#[derive(Debug)]
pub(super) struct Shown {
    pub(super) surface: WlSurface,
    pub(super) shell: Shell,
    viewport: Option<WpViewport>,
    pub(super) stretch: Stretch,
    surroundings: Option<Surroundings>,
    pub(super) contents: Contents,
    pub(super) buffers: Buffers,
    pub(super) walls: HashMap<u32, Wall>,
    pub(super) layers: HashMap<u32, Vec<PlacedLayer>>,
    panes: HashMap<u32, Pane>,
    parts: Vec<Part>,
    pub(super) damage: Rect,
    pub(super) asked: Asked,
    pub(super) told: Asked,
    pub(super) serial: Option<u32>,
    pub(super) is_configured: bool,
    pub(super) is_resized: bool,
    pub(super) leaves_full_screen: bool,
    pub(super) awaits_frame: bool,
    is_drawn: bool,
    veil: Option<WlBuffer>,
}

#[derive(Debug)]
struct Surroundings {
    glass: Option<BlurredSurface>,
    shadow: Option<CastingSurface>,
}

impl Surroundings {
    fn new(globals: &Globals, surface: &WlSurface, is_popup: bool) -> Self {
        let glass = globals.glass.as_ref();
        let shadows = globals.shadows.as_ref().filter(|_| is_popup);
        Self {
            glass: glass.map(|glass| glass.for_surface(surface)),
            shadow: shadows.map(|shadows| shadows.for_surface(surface)),
        }
    }

    fn follow(&self, contents: &Contents, stretch: Stretch) {
        let (width, height) = (
            stretch.side(contents.part.width()) as f32,
            stretch.side(contents.part.height()) as f32,
        );
        let glass = contents.look.glass;
        let radius = glass.map_or(0, |glass| glass.corners.radius) as f32;
        let whole = RoundedRect::new(rikka_types::Rect::new(0.0, 0.0, width, height), radius);
        if let Some(surface) = &self.glass {
            let blurred = glass.and_then(|glass| glass.blurred).map(|area| {
                let corner = contents.part.origin().negated();
                let area = stretch.rect(area.offset(corner));
                let [x, y, right, bottom] =
                    [area.left, area.top, area.right, area.bottom].map(|edge| edge as f32);
                RoundedRect::new(rikka_types::Rect::new(x, y, right - x, bottom - y), radius)
            });
            surface.set_region(blurred.as_slice());
        }
        if let Some(surface) = &self.shadow {
            let casting = contents.casts_shadow.then_some(whole);
            surface.set_region(casting.as_slice());
        }
    }
}

fn take_input(globals: &Globals, surface: &WlSurface, contents: &Contents, stretch: Stretch) {
    let look = &contents.look;
    let shape = if look.is_untouchable {
        Some(Region::default())
    } else {
        look.region.clone()
    };
    let Some(mut shape) = shape else {
        surface.set_input_region(None);
        return;
    };
    shape.offset(contents.part.origin().negated());
    let region = globals.compositor.create_region();
    for part in shape.parts() {
        let part = stretch.rect(*part);
        region.add(part.left, part.top, part.width(), part.height());
    }
    surface.set_input_region(Some(&region));
    region.destroy();
}

fn limit_size(toplevel: &XdgToplevel, contents: &Contents, stretch: Stretch) {
    const UNLIMITED: (i32, i32) = (0, 0);
    let (width, height) = if contents.is_resizable {
        UNLIMITED
    } else {
        let part = contents.part;
        (stretch.side(part.width()), stretch.side(part.height()))
    };
    toplevel.set_min_size(width, height);
    toplevel.set_max_size(width, height);
}

fn buttons_of(contents: &Contents) -> Buttons {
    let mut buttons = Buttons::empty();
    buttons.set(Buttons::MINIMIZE, contents.can_minimize);
    buttons.set(Buttons::MAXIMIZE, contents.can_maximize);
    buttons
}

fn mode_of(contents: &Contents) -> Mode {
    if contents.has_frame {
        Mode::ServerSide
    } else {
        Mode::ClientSide
    }
}

pub(super) struct Opening<'a> {
    pub(super) key: u32,
    pub(super) title: &'a str,
    pub(super) contents: Contents,
}

impl Shown {
    fn new(
        globals: &Globals,
        opening: Opening<'_>,
        shell: impl FnOnce(&WlSurface) -> Shell,
    ) -> Self {
        let surface = globals.compositor.create_surface().with_key(opening.key);
        let shell = shell(&surface);
        surface.commit();
        let part = opening.contents.part;
        let stretch = Stretch::usual();
        take_input(globals, &surface, &opening.contents, stretch);
        let is_popup = !matches!(shell, Shell::Toplevel { .. });
        let surroundings = Surroundings::new(globals, &surface, is_popup);
        surroundings.follow(&opening.contents, stretch);
        let viewporter = globals.viewporter.as_ref();
        Self {
            surroundings: Some(surroundings),
            viewport: viewporter.map(|viewporter| viewporter.get_viewport(&surface)),
            stretch,
            surface,
            shell,
            buffers: Buffers::new(
                part.width(),
                part.height(),
                opening.contents.look.is_translucent(),
                false,
            ),
            contents: opening.contents,
            walls: HashMap::new(),
            layers: HashMap::new(),
            panes: HashMap::new(),
            parts: Vec::new(),
            damage: Rect::from_size(0, 0, part.width(), part.height()),
            asked: Asked::default(),
            told: Asked::default(),
            serial: None,
            is_configured: false,
            is_resized: false,
            leaves_full_screen: false,
            awaits_frame: false,
            is_drawn: false,
            veil: None,
        }
    }

    fn is_blank(&self) -> bool {
        !self.is_drawn && self.layers.values().any(|layers| !layers.is_empty())
    }

    pub(super) fn renew_buffers(&mut self) {
        let part = self.contents.part;
        let (width, height) = (part.width(), part.height());
        let (is_translucent, is_blank) = (self.contents.look.is_translucent(), self.is_blank());
        if !self.buffers.is_for(width, height, is_translucent, is_blank) {
            self.buffers = Buffers::new(width, height, is_translucent, is_blank);
            self.damage = Rect::from_size(0, 0, width, height);
        }
    }

    pub(super) fn toplevel(globals: &Globals, opening: Opening<'_>, place: &Place) -> Self {
        let (key, title) = (opening.key, opening.title);
        let contents = opening.contents.clone();
        Self::new(globals, opening, |surface| {
            let xdg = globals.shell.get_xdg_surface(surface).with_key(key);
            let toplevel = xdg.get_toplevel().with_key(key);
            toplevel.set_app_id(&globals.app_id);
            toplevel.set_title(title);
            if !contents.is_resizable {
                limit_size(&toplevel, &contents, Stretch::usual());
            }
            let decoration = globals
                .decorations
                .as_ref()
                .map(|manager| manager.get_toplevel_decoration(&toplevel).with_key(key));
            if let Some(decoration) = &decoration {
                decoration.set_mode(mode_of(&contents));
            }
            let caption = globals
                .captions
                .as_ref()
                .map(|captions| captions.get_caption(&toplevel));
            if let Some(caption) = &caption {
                caption.set_buttons(buttons_of(&contents));
            }
            let mut shell = Shell::Toplevel {
                caption,
                placement: Placement::new(globals, &toplevel, key),
                xdg,
                toplevel,
                decoration,
            };
            shell.stand(place, Stretch::usual());
            shell
        })
    }

    pub(super) fn stand(&mut self, place: &Place) {
        self.shell.stand(place, self.stretch);
    }

    pub(super) fn awaits_place(&self, serial: u32) -> bool {
        match &self.shell {
            Shell::Toplevel {
                placement: Some(placement),
                ..
            } => placement.serial != serial,
            _ => false,
        }
    }

    pub(super) fn stands_at(&mut self, place: &Place) {
        let stretch = self.stretch;
        if let Shell::Toplevel {
            placement: Some(placement),
            ..
        } = &mut self.shell
        {
            placement.told = place.position.map(|position| stretch.point(position));
        }
    }

    pub(super) fn popup(
        globals: &Globals,
        opening: Opening<'_>,
        parent: &Shell,
        (at, [slides_across, slides_down]): (Point, [bool; 2]),
    ) -> Self {
        let mut adjustment = ConstraintAdjustment::empty();
        adjustment.set(ConstraintAdjustment::SLIDE_X, slides_across);
        adjustment.set(ConstraintAdjustment::SLIDE_Y, slides_down);
        let key = opening.key;
        let part = opening.contents.part;
        let size = Stretch::usual().rect(part.offset(part.origin().negated()));
        Self::new(globals, opening, |surface| {
            let xdg = globals.shell.get_xdg_surface(surface).with_key(key);
            let positioner = globals.shell.create_positioner();
            positioner.set_size(size.width().max(1), size.height().max(1));
            positioner.set_anchor_rect(at.x, at.y, 1, 1);
            positioner.set_anchor(Anchor::TopLeft);
            positioner.set_gravity(Gravity::BottomRight);
            positioner.set_constraint_adjustment(adjustment);
            let (below, layer) = match parent {
                Shell::Toplevel { xdg, .. } | Shell::Popup { xdg, .. } => (Some(xdg), None),
                Shell::Floating(float) => (None, Some(&float.layer)),
            };
            let popup = xdg.get_popup(below, &positioner).with_key(key);
            if let Some(layer) = layer {
                layer.get_popup(&popup);
            }
            positioner.destroy();
            Shell::Popup {
                xdg,
                popup,
                parent: below.cloned(),
            }
        })
    }

    pub(super) fn carries(&self, other: &Self) -> bool {
        match (&self.shell, &other.shell) {
            (Shell::Popup { xdg, .. }, Shell::Popup { parent, .. }) => parent.as_ref() == Some(xdg),
            _ => false,
        }
    }

    pub(super) fn vanish(&mut self, globals: &Globals) {
        if let Shell::Popup { xdg, popup, .. } = &self.shell {
            xdg.take_key::<u32>();
            popup.take_key::<u32>();
        }
        self.surface.take_key::<u32>();
        self.walls.clear();
        self.panes.clear();
        self.surroundings = None;
        let nothing = globals.compositor.create_region();
        self.surface.set_input_region(Some(&nothing));
        nothing.destroy();
        if !self.is_configured {
            return;
        }
        if let Some(serial) = self.serial.take() {
            self.acknowledge(serial);
        }
        self.veil = upload(globals, 1, 1, &[0]).ok();
        if let (Some(viewport), Some(veil)) = (&self.viewport, &self.veil) {
            let part = self.contents.part;
            let [width, height] =
                [part.width(), part.height()].map(|side| self.stretch.side(side).max(1));
            viewport.set_destination(width, height);
            self.surface.attach(Some(veil), 0, 0);
            self.surface.damage_buffer(0, 0, 1, 1);
        }
        self.surface.commit();
    }

    pub(super) fn floating(globals: &Globals, opening: Opening<'_>, floating: Floating) -> Self {
        let Some(layers) = &globals.layers else {
            return Self::toplevel(globals, opening, &Place::default());
        };
        let (key, part) = (opening.key, opening.contents.part);
        Self::new(globals, opening, |surface| {
            let layer = Float::layer(layers, surface, key);
            Shell::Floating(Float::new(globals, layers, layer, part, floating))
        })
    }

    pub(super) fn float(&self) -> Option<&Float> {
        match &self.shell {
            Shell::Floating(float) => Some(float),
            _ => None,
        }
    }

    pub(super) fn move_float(&mut self, globals: &Globals, contents: Contents, at: Point) {
        if !contents.looks_like(&self.contents) {
            self.fit(globals, contents, None);
        }
        if let Some(float) = self.float() {
            float.place(at);
        }
        self.surface.commit();
    }

    pub(super) fn ends_outside(&self) -> bool {
        self.float().is_some_and(Float::ends_outside)
    }

    pub(super) fn release_keyboard(&self) {
        if let Some(float) = self.float() {
            float.release_keyboard(&self.surface);
        }
    }

    pub(super) fn acknowledge(&self, serial: u32) {
        match &self.shell {
            Shell::Toplevel { xdg, .. } | Shell::Popup { xdg, .. } => xdg.ack_configure(serial),
            Shell::Floating(float) => float.layer.ack_configure(serial),
        }
    }

    pub(super) fn fit(&mut self, globals: &Globals, contents: Contents, serial: Option<u32>) {
        let part = contents.part;
        let stretch = Stretch::new(&self.asked, part.width(), part.height());
        if contents.look != self.contents.look || stretch != self.stretch {
            take_input(globals, &self.surface, &contents, stretch);
        }
        if let Some(surroundings) = &self.surroundings {
            surroundings.follow(&contents, stretch);
        }
        for wall in self.walls.values_mut() {
            wall.follow(stretch);
        }
        if let Some(float) = self.float() {
            float.size(part);
        }
        if let Shell::Toplevel {
            toplevel,
            decoration,
            caption,
            ..
        } = &self.shell
        {
            if !contents.is_resizable || !self.contents.is_resizable {
                limit_size(toplevel, &contents, Stretch::usual());
            }
            if contents.has_frame != self.contents.has_frame
                && let Some(decoration) = decoration
            {
                decoration.set_mode(mode_of(&contents));
            }
            if buttons_of(&contents) != buttons_of(&self.contents)
                && let Some(caption) = caption
            {
                caption.set_buttons(buttons_of(&contents));
            }
        }
        let size = |part: Rect| (part.width(), part.height());
        let has_new_size = stretch != self.stretch || size(part) != size(self.contents.part);
        self.is_resized = contents.is_sized_by_program && (self.is_resized || has_new_size);
        self.stretch = stretch;
        self.contents = contents;
        self.arrange_levels(globals);
        self.renew_buffers();
        self.take_damage(Rect::from_size(0, 0, part.width(), part.height()));
        if serial.is_some() {
            self.serial = serial;
            self.is_configured = true;
        }
    }

    pub(super) fn commit_placement(&self) {
        if self.is_configured {
            self.surface.commit();
        }
    }

    pub(super) fn note_drawn(&mut self, area: Rect) {
        self.is_drawn = true;
        self.renew_buffers();
        self.take_damage(area);
    }

    fn take_damage(&mut self, area: Rect) {
        self.damage = self.damage.union(&area);
        self.buffers.damage(&area);
        for pane in self.panes.values_mut() {
            pane.damage(area);
        }
    }

    pub(super) fn release(&mut self, buffer: &WlBuffer) -> bool {
        self.buffers.release(buffer) || { self.panes.values_mut() }.any(|pane| pane.release(buffer))
    }

    pub(super) fn refresh_panes(&mut self, globals: &Globals) -> Result<bool, Error> {
        for part in &self.parts {
            if let Some(pane) = self.panes.get_mut(&part.window)
                && !pane.refresh(globals, part, &self.contents)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn arrange_levels(&mut self, globals: &Globals) {
        self.confine_walls();
        let levels = self.levels();
        self.place_panes(globals, &levels);
        self.stack(&levels);
    }

    fn levels(&self) -> Vec<Level> {
        let has_layers = |window: u32, is_above: bool| {
            let mut layers = self.layers.get(&window).into_iter().flatten();
            layers.any(|layer| layer.is_above_children == is_above)
        };
        let leaf = |part: &Part| Leaf {
            window: part.window,
            within: part.within,
            is_painted: part.is_painted && part.is_visible && !part.clip.is_empty(),
            is_apart: part.overlay.is_some() && part.is_visible && !part.clip.is_empty(),
            has_pictures: self.walls.contains_key(&part.window) || has_layers(part.window, false),
            has_pictures_above: has_layers(part.window, true),
        };
        levels(&self.parts.iter().map(leaf).collect::<Vec<_>>())
    }

    fn place_panes(&mut self, globals: &Globals, levels: &[Level]) {
        self.panes
            .retain(|window, _| levels.contains(&Level::Painted(*window)));
        let Some(gallery) = &globals.gallery else {
            return;
        };
        let part = self.contents.part;
        let whole = Rect::from_size(0, 0, part.width(), part.height());
        for part in &self.parts {
            if !levels.contains(&Level::Painted(part.window)) {
                continue;
            }
            if !self.panes.contains_key(&part.window) {
                let pane = Pane::new(globals, gallery, &self.surface);
                self.panes.extend(pane.map(|pane| (part.window, pane)));
            }
            let area = part.clip.intersection(&whole);
            if let Some(pane) = self.panes.get_mut(&part.window)
                && pane.place(area, self.stretch, part, &self.contents.look)
            {
                self.damage = self.damage.union(&area);
            }
        }
    }

    fn stack(&self, levels: &[Level]) {
        let mut keys: Vec<u32> = Vec::new();
        let mut surfaces = Vec::new();
        for level in levels {
            let (window, is_above) = match *level {
                Level::Painted(window) => {
                    surfaces.extend(self.panes.get(&window).map(Pane::surfaces));
                    continue;
                }
                Level::Pictures(window) => (window, false),
                Level::PicturesAbove(window) => (window, true),
            };
            let layers = { self.layers.get(&window).into_iter().flatten() }
                .filter(|layer| layer.is_above_children == is_above)
                .map(|layer| layer.surface);
            for key in { (!is_above).then_some(window).into_iter() }.chain(layers) {
                if let Some(wall) = self.walls.get(&key)
                    && !keys.contains(&key)
                {
                    keys.push(key);
                    surfaces.push(wall.surfaces());
                }
            }
        }
        let unknown = self.walls.iter().filter(|(key, _)| !keys.contains(key));
        surfaces.extend(unknown.map(|(_, wall)| wall.surfaces()));
        for pair in surfaces.windows(2) {
            pair[1].0.place_above(pair[0].1);
        }
    }

    pub(super) fn set_parts(&mut self, globals: &Globals, parts: Vec<Part>) {
        if parts == self.parts {
            return;
        }
        self.parts = parts;
        let is_there = |target: &u32| self.parts.iter().any(|part| part.window == *target);
        self.layers.retain(|target, _| is_there(target));
        let layers: Vec<u32> = { self.layers.values().flatten() }
            .map(|layer| layer.surface)
            .collect();
        self.walls
            .retain(|key, _| layers.contains(key) || is_there(key));
        self.arrange_levels(globals);
        self.commit_placement();
    }

    fn confine_walls(&mut self) {
        let opacity = f32::from(self.contents.look.opacity) / f32::from(u8::MAX);
        for wall in self.walls.values_mut() {
            wall.fade(opacity);
        }
        for part in &self.parts {
            if let Some(wall) = self.walls.get_mut(&part.window) {
                wall.follow_client(part.client.origin());
                wall.confine(part.clip, part.is_visible);
            }
            for layer in self.layers.get(&part.window).into_iter().flatten() {
                if let Some(wall) = self.walls.get_mut(&layer.surface) {
                    wall.confine(part.clip, part.is_visible);
                }
            }
        }
    }

    pub(super) fn state_size(&self) {
        let part = self.contents.part;
        let width = self.stretch.side(part.width()).max(1);
        let height = self.stretch.side(part.height()).max(1);
        if let Shell::Toplevel { xdg, .. } | Shell::Popup { xdg, .. } = &self.shell {
            xdg.set_window_geometry(0, 0, width, height);
        }
        if let Some(viewport) = &self.viewport {
            if self.stretch == Stretch::NONE {
                viewport.set_destination(-1, -1);
            } else {
                viewport.set_destination(width, height);
            }
        }
    }

    pub(super) fn arrange(&mut self, arrangement: Arrangement) {
        let Shell::Toplevel { toplevel, .. } = &self.shell else {
            return;
        };
        self.leaves_full_screen = arrangement == Arrangement::Normal && self.asked.is_fullscreen;
        match arrangement {
            Arrangement::Normal => {
                toplevel.unset_fullscreen();
                toplevel.unset_maximized();
            }
            Arrangement::Maximized => toplevel.set_maximized(),
            Arrangement::Minimized => toplevel.set_minimized(),
            Arrangement::Fullscreen => toplevel.set_fullscreen(None),
        }
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.walls.clear();
        self.panes.clear();
        self.surroundings = None;
        if let Some(viewport) = &self.viewport {
            viewport.destroy();
        }
        match &self.shell {
            Shell::Toplevel {
                xdg,
                toplevel,
                decoration,
                caption,
                placement,
            } => {
                if let Some(caption) = caption {
                    caption.destroy();
                }
                if let Some(decoration) = decoration {
                    decoration.destroy();
                }
                if let Some(placement) = placement {
                    placement.placed.destroy();
                }
                toplevel.destroy();
                xdg.destroy();
            }
            Shell::Popup { xdg, popup, .. } => {
                popup.destroy();
                xdg.destroy();
            }
            Shell::Floating(float) => float.end(),
        }
        self.surface.destroy();
        if let Some(veil) = &self.veil {
            veil.destroy();
        }
    }
}
