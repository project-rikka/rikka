mod awake;
mod buffers;
mod colors;
mod dragging;
mod floating;
mod meter;
mod moments;
mod panes;
mod pictures;
mod seat;
mod stretch;
mod toplevel;
mod worker;
mod writing;

use std::os::fd::OwnedFd;
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_graphics::{ColorSpace, Frame, Light};
use rikka_nt_kernel::subsystem::{process_id, wants_display};
use rikka_nt_measures::cover::Cover;
use rikka_nt_shared::{Descriptor, Mutex, OnceLock};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::dragging::Start;
use crate::gdi::{Format, Surface};
use crate::geometry::{Point, Rect, Region};
use crate::input::Hold;
use crate::metrics::Screen;
use crate::windows::Look;
use crate::worlds::{Fineness, World};
use crate::writing::Field;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) owners: Vec<u32>,
    pub(crate) corner: Point,
    pub(crate) is_chosen: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Toplevel(Standing),
    Popup {
        parent: u32,
        at: Point,
        is_kept_on_screen: [bool; 2],
        otherwise: Floating,
    },
    Floating(Floating),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Toplevel,
    Popup,
}

#[derive(Clone, Copy, Debug)]
struct Home {
    process: u32,
    form: Option<Form>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Floating {
    pub(crate) at: Point,
    pub(crate) keyboard: Keyboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keyboard {
    None,
    Own,
    OwnUntilPressedOutside,
    Owner(u32),
}

#[derive(Clone, Debug)]
pub(crate) struct Contents {
    pub(crate) surface: Arc<Mutex<Surface>>,
    pub(crate) part: Rect,
    pub(crate) casts_shadow: bool,
    pub(crate) has_frame: bool,
    pub(crate) can_minimize: bool,
    pub(crate) can_maximize: bool,
    pub(crate) is_resizable: bool,
    pub(crate) is_sized_by_program: bool,
    pub(crate) look: Look,
}

impl Contents {
    fn looks_like(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.surface, &other.surface)
            && self.part == other.part
            && self.casts_shadow == other.casts_shadow
            && self.look == other.look
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrangement {
    Normal,
    Maximized,
    Minimized,
    Fullscreen,
}

pub(crate) type Edge = u32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pointer {
    Hidden,
    Picture {
        width: i32,
        height: i32,
        hotspot: Point,
        pixels: Arc<Vec<u32>>,
    },
}

#[derive(Debug)]
enum Command {
    Show {
        window: u32,
        role: Role,
        title: String,
        contents: Contents,
    },
    Fit {
        window: u32,
        contents: Contents,
        serial: Option<u32>,
    },
    Hide(u32),
    Stand(u32, Standing),
    Title(u32, String),
    Arrange(u32, Arrangement),
    StartMove(u32),
    StartResize(u32, Edge),
    Pointer(Pointer),
    Warp(u32, Point),
    Demand(u32),
    Attend(Option<Field>),
    KeepAwake(bool),
    Caret(u32, Rect),
    Drag(Start),
    CancelDrag,
    AnswerDrag(u32),
    FetchDrag(String, OwnedFd),
    FinishDrag(u32),
    Hold(u32, Hold, Point),
    Picture {
        window: u32,
        target: u32,
        client: Option<Rect>,
        frame: Frame,
    },
    Layers {
        window: u32,
        target: u32,
        layers: Vec<PlacedLayer>,
    },
    Parts(u32, Vec<Part>),
}

#[derive(Clone, Debug)]
pub(crate) struct Overlay {
    pub(crate) surface: Arc<Mutex<Surface>>,
    pub(crate) look: Look,
}

impl PartialEq for Overlay {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.surface, &other.surface) && self.look == other.look
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub(crate) window: u32,
    pub(crate) within: u32,
    pub(crate) rect: Rect,
    pub(crate) client: Rect,
    pub(crate) clip: Rect,
    pub(crate) is_visible: bool,
    pub(crate) is_painted: bool,
    pub(crate) overlay: Option<Overlay>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacedLayer {
    pub(crate) surface: u32,
    pub(crate) area: Rect,
    pub(crate) source: [f32; 4],
    pub(crate) opacity: f32,
    pub(crate) is_above_children: bool,
}

#[derive(Debug, Default)]
struct Shared {
    commands: Vec<Command>,
    damage: FxHashMap<u32, Rect>,
    wants_flush: bool,
}

#[derive(Debug)]
struct Link {
    shared: Mutex<Shared>,
    notifier: Descriptor,
}

impl Link {
    fn wake(&self) {
        if let Err(error) = rustix::io::write(&self.notifier, &1u64.to_ne_bytes()) {
            tracing::error!(%error, "failed to wake display thread");
        }
    }

    fn send(&self, command: Command) {
        self.shared.lock().commands.push(command);
        self.wake();
    }
}

#[derive(Clone, Debug)]
struct Features {
    screen: Screen,
    fineness: Fineness,
    modifiers: Vec<(u32, u64)>,
    spaces: Vec<ColorSpace>,
    is_headless: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Display {
    features: OnceLock<Features>,
    light: Mutex<Option<Light>>,
    links: Mutex<FxHashMap<u32, Arc<Link>>>,
    homes: Mutex<FxHashMap<u32, Home>>,
    surfaces: Mutex<FxHashMap<u32, Arc<Mutex<Surface>>>>,
    pictured: Mutex<FxHashSet<u32>>,
    covers: Mutex<FxHashMap<u32, FxHashMap<u32, Cover>>>,
    chosen: Mutex<Option<Chosen>>,
}

#[derive(Clone, Copy, Debug)]
struct Chosen {
    screen: Option<Screen>,
    depth: u32,
    process: u32,
}

pub(crate) const FULL_DEPTH: u32 = 32;
pub(crate) const DEPTHS: [u32; 3] = [8, 16, FULL_DEPTH];

pub(crate) const HEADLESS: Screen = Screen {
    width: 1920,
    height: 1080,
    refresh: 60_000,
};

impl Display {
    pub(crate) fn open(&self) {
        let known = self.features.get();
        if known.is_some_and(|features| features.is_headless) {
            return;
        }
        let features = match worker::start() {
            Ok((link, features)) => {
                self.links.lock().insert(process_id(), link);
                self.keep_awake(wants_display());
                features
            }
            Err(error) => {
                tracing::warn!(%error, "no display: windows stay unseen");
                Features {
                    screen: HEADLESS,
                    fineness: Fineness::default(),
                    modifiers: Vec::new(),
                    spaces: Vec::new(),
                    is_headless: true,
                }
            }
        };
        self.features.get_or_init(|| features);
    }

    pub(crate) fn screen(&self) -> Screen {
        self.screen_in(World::current())
    }

    pub(crate) fn screen_in(&self, world: World) -> Screen {
        self.chosen().unwrap_or_else(|| {
            let own = self.own_screen();
            let whole = Rect::from_size(0, 0, own.width, own.height);
            let seen = self.fineness().rect(whole, World::Exact, world);
            Screen {
                width: seen.width(),
                height: seen.height(),
                refresh: own.refresh,
            }
        })
    }

    pub(crate) fn fineness(&self) -> Fineness {
        let features = self.features.get();
        features.map_or_else(Fineness::default, |features| features.fineness)
    }

    pub(crate) fn grain(&self) -> f64 {
        self.fineness().grain(World::current())
    }

    pub(crate) fn chosen(&self) -> Option<Screen> {
        self.chosen.lock().and_then(|chosen| chosen.screen)
    }

    pub(crate) fn depth(&self) -> u32 {
        self.chosen.lock().map_or(FULL_DEPTH, |chosen| chosen.depth)
    }

    pub(crate) fn choose(&self, screen: Option<Screen>, depth: u32) -> bool {
        let screen = screen.filter(|screen| *screen != self.own_screen());
        let mut chosen = self.chosen.lock();
        let before = chosen.map_or((None, FULL_DEPTH), |chosen| (chosen.screen, chosen.depth));
        *chosen = (screen.is_some() || depth != FULL_DEPTH).then(|| Chosen {
            screen,
            depth,
            process: process_id(),
        });
        before != (screen, depth)
    }

    pub(crate) fn is_chosen_by(&self, process: u32) -> bool {
        let chosen = *self.chosen.lock();
        chosen.is_some_and(|chosen| chosen.process == process)
    }

    pub(crate) fn light(&self) -> Light {
        self.light.lock().unwrap_or(Light::USUAL)
    }

    pub(crate) fn set_light(&self, light: Light) -> bool {
        let before = self.light.lock().replace(light);
        before.is_some_and(|before| before != light)
    }

    pub(crate) fn takes(&self, space: ColorSpace) -> bool {
        let features = self.features.get();
        space == ColorSpace::Srgb
            || features.is_some_and(|features| features.spaces.contains(&space))
    }

    pub(crate) fn own_screen(&self) -> Screen {
        self.features
            .get()
            .map_or(HEADLESS, |features| features.screen)
    }

    pub(crate) fn is_headless(&self) -> bool {
        self.features
            .get()
            .is_none_or(|features| features.is_headless)
    }

    pub(crate) fn forget_process(&self, process: u32) {
        self.links.lock().remove(&process);
        self.homes.lock().retain(|_, home| home.process != process);
    }

    fn link_of(&self, process: u32) -> Option<Arc<Link>> {
        self.links.lock().get(&process).cloned()
    }

    fn link_to(&self, window: u32) -> Option<Arc<Link>> {
        let home = self.homes.lock().get(&window).copied()?;
        self.link_of(home.process)
    }

    pub(crate) fn form(&self, window: u32) -> Option<Form> {
        self.homes.lock().get(&window)?.form
    }

    pub(crate) fn is_shown_here(&self, window: u32) -> bool {
        let home = self.homes.lock().get(&window).copied();
        home.is_some_and(|home| home.process == process_id() && home.form.is_some())
    }

    fn send(&self, window: u32, command: Command) {
        if let Some(link) = self.link_to(window) {
            link.send(command);
        }
    }

    pub(crate) fn surface(&self, window: u32) -> Option<Arc<Mutex<Surface>>> {
        self.surfaces.lock().get(&window).cloned()
    }

    pub(crate) fn resize_surface(
        &self,
        window: u32,
        width: i32,
        height: i32,
        keep: Option<(Rect, Point)>,
    ) -> Result<Arc<Mutex<Surface>>, NtStatus> {
        let (width, height) = (width.max(1), height.max(1));
        if let Some(present) = self.surface(window) {
            let size = present.lock().bounds();
            if (size.width(), size.height()) == (width, height) {
                return Ok(present);
            }
        }
        let mut fresh = Surface::new(width, height, Format::Rgb32, false);
        if let (Some(old), Some((from, to))) = (self.surface(window), keep) {
            fresh.take_from(&old.lock(), from, to);
        }
        let fresh = Arc::new(Mutex::new(fresh));
        self.surfaces.lock().insert(window, fresh.clone());
        Ok(fresh)
    }

    pub(crate) fn drop_surface(&self, window: u32) {
        self.surfaces.lock().remove(&window);
    }

    pub(crate) fn show(&self, window: u32, role: Role, title: String, contents: Contents) {
        let home = Home {
            process: process_id(),
            form: Some(match role {
                Role::Toplevel(_) => Form::Toplevel,
                Role::Popup { .. } | Role::Floating(_) => Form::Popup,
            }),
        };
        self.homes.lock().insert(window, home);
        self.send(
            window,
            Command::Show {
                window,
                role,
                title,
                contents,
            },
        );
    }

    pub(crate) fn fit(&self, window: u32, contents: Contents, serial: Option<u32>) {
        self.send(
            window,
            Command::Fit {
                window,
                contents,
                serial,
            },
        );
    }

    pub(crate) fn hide(&self, window: u32) {
        let form = {
            let mut homes = self.homes.lock();
            homes.get_mut(&window).and_then(|home| home.form.take())
        };
        if form.is_some() {
            self.send(window, Command::Hide(window));
        }
    }

    pub(crate) fn forget(&self, window: u32) {
        self.hide(window);
        self.homes.lock().remove(&window);
        self.drop_surface(window);
        self.pictured.lock().remove(&window);
        let mut covers = self.covers.lock();
        covers.remove(&window);
        for within in covers.values_mut() {
            within.remove(&window);
        }
    }

    pub(crate) fn stand(&self, window: u32, standing: Standing) {
        self.send(window, Command::Stand(window, standing));
    }

    pub(crate) fn set_title(&self, window: u32, title: String) {
        self.send(window, Command::Title(window, title));
    }

    pub(crate) fn arrange(&self, window: u32, arrangement: Arrangement) {
        self.send(window, Command::Arrange(window, arrangement));
    }

    pub(crate) fn start_move(&self, window: u32) {
        self.send(window, Command::StartMove(window));
    }

    pub(crate) fn start_resize(&self, window: u32, edge: Edge) {
        self.send(window, Command::StartResize(window, edge));
    }

    pub(crate) fn set_pointer(&self, window: Option<u32>, pointer: Pointer) {
        let link = window.and_then(|window| self.link_to(window));
        if let Some(link) = link.or_else(|| self.link_of(process_id())) {
            link.send(Command::Pointer(pointer));
        }
    }

    pub(crate) fn demand_attention(&self, window: u32) {
        self.send(window, Command::Demand(window));
    }

    pub(crate) fn warp(&self, window: u32, at: Point) {
        self.send(window, Command::Warp(window, at));
    }

    pub(crate) fn attend(&self, field: Option<Field>) {
        self.send_own(Command::Attend(field));
    }

    fn send_own(&self, command: Command) -> bool {
        let link = self.link_of(process_id());
        let is_there = link.is_some();
        if let Some(link) = link {
            link.send(command);
        }
        is_there
    }

    pub(crate) fn start_drag(&self, start: Start) -> bool {
        self.send_own(Command::Drag(start))
    }

    pub(crate) fn cancel_drag(&self) {
        self.send_own(Command::CancelDrag);
    }

    pub(crate) fn answer_drag(&self, effect: u32) {
        self.send_own(Command::AnswerDrag(effect));
    }

    pub(crate) fn fetch_drag(&self, mime: String, to: OwnedFd) -> bool {
        self.send_own(Command::FetchDrag(mime, to))
    }

    pub(crate) fn finish_drag(&self, effect: u32) {
        self.send_own(Command::FinishDrag(effect));
    }

    pub(crate) fn keep_awake(&self, is_wanted: bool) {
        if let Some(link) = self.link_of(process_id()) {
            link.send(Command::KeepAwake(is_wanted));
        }
    }

    pub(crate) fn show_caret(&self, window: u32, area: Rect) {
        self.send(window, Command::Caret(window, area));
    }

    pub(crate) fn hold(&self, window: u32, hold: Hold, at: Point) {
        self.send(window, Command::Hold(window, hold, at));
    }

    pub(crate) fn modifiers(&self, format: u32) -> Vec<u64> {
        let features = self.features.get();
        features
            .map_or(&[][..], |features| &features.modifiers)
            .iter()
            .filter(|(known, _)| *known == format)
            .map(|(_, modifier)| *modifier)
            .collect()
    }

    pub(crate) fn show_picture(
        &self,
        window: u32,
        target: u32,
        client: Option<Rect>,
        frame: Frame,
    ) -> bool {
        let link = self.link_to(window);
        let is_shown = link.is_some();
        if let Some(link) = link {
            link.send(Command::Picture {
                window,
                target,
                client,
                frame,
            });
        }
        is_shown
    }

    pub(crate) fn arrange_layers(
        &self,
        window: u32,
        target: u32,
        layers: Vec<PlacedLayer>,
    ) -> bool {
        let link = self.link_to(window);
        let is_shown = link.is_some();
        if let Some(link) = link {
            link.send(Command::Layers {
                window,
                target,
                layers,
            });
        }
        is_shown
    }

    pub(crate) fn has_pictures(&self, window: u32) -> bool {
        self.pictured.lock().contains(&window)
    }

    pub(crate) fn note_pictures(&self, window: u32) -> bool {
        !self.has_pictures(window) && self.pictured.lock().insert(window)
    }

    pub(crate) fn present_over(
        &self,
        window: u32,
        target: u32,
        client: Rect,
        area: Rect,
    ) -> Option<Rect> {
        let mut covers = self.covers.lock();
        let within = covers.entry(window).or_default();
        within.entry(target).or_default().present(client, area)
    }

    pub(crate) fn paint_over(&self, window: u32, area: &Rect, clip: &Region) {
        let mut covers = self.covers.lock();
        for cover in covers
            .get_mut(&window)
            .into_iter()
            .flat_map(FxHashMap::values_mut)
        {
            for part in clip.parts() {
                cover.paint(&part.intersection(area));
            }
        }
    }

    pub(crate) fn set_parts(&self, window: u32, parts: Vec<Part>) {
        self.send(window, Command::Parts(window, parts));
    }

    pub(crate) fn damage(&self, window: u32, area: Rect) {
        if area.is_empty() {
            return;
        }
        let Some(link) = self.link_to(window) else {
            return;
        };
        let mut shared = link.shared.lock();
        let is_first = shared.damage.is_empty();
        let damage = shared.damage.entry(window).or_default();
        *damage = damage.union(&area);
        drop(shared);
        if is_first {
            link.wake();
        }
    }

    pub(crate) fn flush(&self) {
        let Some(link) = self.link_of(process_id()) else {
            return;
        };
        let mut shared = link.shared.lock();
        if shared.damage.is_empty() || shared.wants_flush {
            return;
        }
        shared.wants_flush = true;
        drop(shared);
        link.wake();
    }
}
