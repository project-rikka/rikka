use std::collections::HashMap;
use std::sync::Arc;

use rikka_nt_graphics::ShownWindow;
use rikka_nt_kernel::subsystem::current_thread_id;
use rikka_nt_measures::scroll::Bar;
use rikka_nt_measures::stacking::{Kin, place_in_background};
use rustc_hash::FxHashMap;

use crate::app_frame::AppFrame;
use crate::atoms::Atoms;
use crate::attention::{Attention, Attentions};
use crate::classes::{ClassId, Classes};
use crate::composed::{Composition, EXTENDED_NO_BITMAP, Glass};
use crate::display::Part;
use crate::frame;
use crate::gdi::region::RegionObject;
use crate::geometry::{Point, Rect, Region};
use crate::handles::{HandleKind, Handles};
use crate::heap::Heap;
use crate::input::Configured;
use crate::layout::{desktop_info, server_info, window as field};
use crate::menus::Menus;
use crate::metrics::Dots;
use crate::procedures::{Procedure, Procedures};
use crate::session::{DESKTOP_IDENTITY, DESKTOP_INFO_AT};
use crate::standing::Standing;
use crate::worlds::{self, Fineness, World, Worlds};

pub(crate) const STYLE_CHILD: u32 = 0x4000_0000;
pub(crate) const STYLE_POPUP: u32 = 0x8000_0000;
pub(crate) const STYLE_MINIMIZED: u32 = 0x2000_0000;
pub(crate) const STYLE_VISIBLE: u32 = 0x1000_0000;
pub(crate) const STYLE_DISABLED: u32 = 0x0800_0000;
pub(crate) const STYLE_CLIP_SIBLINGS: u32 = 0x0400_0000;
pub(crate) const STYLE_CLIP_CHILDREN: u32 = 0x0200_0000;
pub(crate) const STYLE_MAXIMIZED: u32 = 0x0100_0000;
pub(crate) const STYLE_CAPTION: u32 = 0x00c0_0000;
pub(crate) const STYLE_BORDER: u32 = 0x0080_0000;
pub(crate) const STYLE_DIALOG_FRAME: u32 = 0x0040_0000;
pub(crate) const STYLE_VERTICAL_SCROLL: u32 = 0x0020_0000;
pub(crate) const STYLE_HORIZONTAL_SCROLL: u32 = 0x0010_0000;
pub(crate) const STYLE_THICK_FRAME: u32 = 0x0004_0000;
pub(crate) const STYLE_SYSTEM_MENU: u32 = 0x0008_0000;
pub(crate) const STYLE_MINIMIZE_BOX: u32 = 0x0002_0000;
pub(crate) const STYLE_MAXIMIZE_BOX: u32 = 0x0001_0000;

pub(crate) const EXTENDED_DIALOG_FRAME: u32 = 0x0000_0001;
pub(crate) const EXTENDED_WINDOW_EDGE: u32 = 0x0000_0100;
pub(crate) const EXTENDED_CLIENT_EDGE: u32 = 0x0000_0200;
pub(crate) const EXTENDED_STATIC_EDGE: u32 = 0x0002_0000;
pub(crate) const EXTENDED_TOOL_WINDOW: u32 = 0x0000_0080;
pub(crate) const EXTENDED_NO_ACTIVATE: u32 = 0x0800_0000;
pub(crate) const EXTENDED_APP_WINDOW: u32 = 0x0004_0000;
pub(crate) const EXTENDED_TOPMOST: u32 = 0x0000_0008;
pub(crate) const EXTENDED_LEFT_SCROLL_BAR: u32 = 0x0000_4000;
pub(crate) const EXTENDED_TRANSPARENT: u32 = 0x0000_0020;
pub(crate) const EXTENDED_LAYERED: u32 = 0x0008_0000;
pub(crate) const EXTENDED_MDI_CHILD: u32 = 0x0000_0040;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum Reshaping {
    #[default]
    None,
    Ongoing {
        asked: Option<Configured>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShownIn {
    pub(crate) window: u32,
    pub(crate) corner: Point,
    pub(crate) clip: Rect,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Overtaking {
    pub(crate) front: u32,
    pub(crate) behind: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sheet {
    Shared,
    Painted,
    Given,
}

#[derive(Clone, Debug)]
pub(crate) struct Window {
    pub(crate) handle: u32,
    pub(crate) shown_in: Option<ShownIn>,
    pub(crate) standing: Standing,
    pub(crate) app_frame: Option<AppFrame>,
    pub(crate) thread: u32,
    pub(crate) process: u32,
    pub(crate) class: ClassId,
    pub(crate) class_at: usize,
    pub(crate) style: u32,
    pub(crate) extended_style: u32,
    pub(crate) instance: u64,
    pub(crate) procedure: u64,
    pub(crate) is_ansi: bool,
    pub(crate) is_dialog: bool,
    state: u64,
    pub(crate) system_menu: u32,
    pub(crate) own_dc: u32,
    pub(crate) function: u16,
    pub(crate) parent: u32,
    pub(crate) owner: u32,
    pub(crate) children: Vec<u32>,
    pub(crate) rect: Rect,
    pub(crate) client: Rect,
    pub(crate) normal: Rect,
    pub(crate) returns_to_maximized: bool,
    pub(crate) reshaping: Reshaping,
    pub(crate) identifier: u64,
    pub(crate) user_data: u64,
    pub(crate) theme: u64,
    pub(crate) title: String,
    title_at: Option<usize>,
    pub(crate) extra: u64,
    pub(crate) extra_len: u32,
    pub(crate) update: Region,
    pub(crate) is_painted: bool,
    pub(crate) sheet: Sheet,
    pub(crate) needs_erase: bool,
    pub(crate) needs_frame: bool,
    pub(crate) needs_paint_message: bool,
    pub(crate) stands_for: Option<(u32, u32)>,
    pub(crate) scroll_bars: [ScrollState; 2],
    pub(crate) pixel_format: Option<i32>,
    pub(crate) blocks_end: Option<String>,
    pub(crate) input_context: u64,
    pub(crate) touch: Option<u32>,
    pub(crate) gestures: Vec<[u32; 3]>,
    pub(crate) properties: HashMap<u16, u64>,
    pub(crate) is_destroyed: bool,
    pub(crate) small_icon: u64,
    pub(crate) icon: u64,
    pub(crate) look: Look,
    pub(crate) composition: Composition,
    pub(crate) shown_shape: Option<(u32, Arc<RegionObject>)>,
    pub(crate) help: u32,
    pub(crate) affinity: u32,
    pub(crate) is_hidden_by_owner: bool,
    pub(crate) stands_on_desktop: bool,
    pub(crate) awaits_size: bool,
    pub(crate) world: World,
    pub(crate) dots: Dots,
    scaling: u32,
    pub(crate) at: usize,
}

impl Window {
    fn is_root(&self) -> bool {
        self.parent == 0
    }

    pub(crate) fn is_apart(&self) -> bool {
        self.sheet != Sheet::Shared
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.style & STYLE_VISIBLE != 0 && !self.composition.is_cloaked()
    }

    pub(crate) fn needs_paint(&self) -> bool {
        !self.update.is_empty() || self.needs_paint_message
    }

    pub(crate) fn shape(&self) -> Region {
        match &self.look.region {
            Some(region) => {
                let mut region = region.clone();
                region.offset(self.rect.origin());
                region.clip(&self.rect);
                region
            }
            None => self.rect.into(),
        }
    }

    pub(crate) fn contains(&self, point: Point) -> bool {
        let inside = Point {
            x: point.x - self.rect.left,
            y: point.y - self.rect.top,
        };
        self.rect.contains(point)
            && self
                .look
                .region
                .as_ref()
                .is_none_or(|region| region.contains(inside))
    }

    pub(crate) fn change_state(&mut self, bits: u32, is_set: bool) {
        let mask = |first: u32| (bits & 0xff) << (((bits >> 8) - first) * 8);
        let change = |marks: &mut u32, mask: u32| {
            if is_set {
                *marks |= mask;
            } else {
                *marks &= !mask;
            }
        };
        match bits >> 8 & 0xf {
            byte @ 0..8 => {
                let mask = u64::from(bits & 0xff) << (byte * 8);
                if is_set {
                    self.state |= mask;
                } else {
                    self.state &= !mask;
                }
            }
            8..12 => change(&mut self.extended_style, mask(8)),
            _ => change(&mut self.style, mask(12)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScrollState {
    pub(crate) bar: Bar,
    pub(crate) disabled: u32,
}

impl ScrollState {
    pub(crate) const BOTH_ARROWS: u32 = 3;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) region: Option<Region>,
    pub(crate) opacity: u8,
    pub(crate) key: Option<u32>,
    pub(crate) glass: Option<Glass>,
    pub(crate) has_alpha: bool,
    pub(crate) is_untouchable: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            region: None,
            opacity: u8::MAX,
            key: None,
            glass: None,
            has_alpha: false,
            is_untouchable: false,
        }
    }
}

impl Look {
    pub(crate) fn forget_layering(&mut self) {
        (self.key, self.opacity, self.has_alpha) = (None, u8::MAX, false);
    }

    pub(crate) fn is_translucent(&self) -> bool {
        self.has_alpha || !self.is_copied()
    }

    pub(crate) fn is_copied(&self) -> bool {
        self.region.is_none()
            && self.opacity == u8::MAX
            && self.key.is_none()
            && self.glass.is_none()
    }

    pub(crate) fn shade(&self, pixel: u32, at: Point) -> u32 {
        const OPAQUE: u32 = 0xff00_0000;
        let is_outside = || {
            self.region
                .as_ref()
                .is_some_and(|region| !region.contains(at))
        };
        if self.key == Some(pixel & !OPAQUE) || is_outside() {
            return 0;
        }
        let pixel = match &self.glass {
            Some(glass) => glass.shade(pixel, at),
            None if self.has_alpha => pixel,
            None => pixel | OPAQUE,
        };
        let opacity = u32::from(self.opacity);
        let channels = pixel.to_le_bytes();
        u32::from_le_bytes(
            channels.map(|channel| ((u32::from(channel) * opacity + 127) / 255) as u8),
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) struct NewWindow {
    pub(crate) standing: Standing,
    pub(crate) app_frame: Option<AppFrame>,
    pub(crate) thread: u32,
    pub(crate) process: u32,
    pub(crate) class: ClassId,
    pub(crate) style: u32,
    pub(crate) extended_style: u32,
    pub(crate) instance: u64,
    pub(crate) parent: u32,
    pub(crate) owner: u32,
    pub(crate) rect: Rect,
    pub(crate) identifier: u64,
    pub(crate) title: String,
}

#[derive(Debug)]
pub(crate) struct Windows {
    all: FxHashMap<u32, Window>,
    pub(crate) classes: Classes,
    pub(crate) atoms: Atoms,
    pub(crate) handles: Handles,
    pub(crate) heap: Heap,
    pub(crate) menus: Menus,
    pub(crate) root: u32,
    pub(crate) attentions: Attentions,
    pub(crate) procedures: Procedures,
    pub(crate) foreground: u32,
    pub(crate) fineness: Fineness,
    shell: [u32; ShellRole::ALL.len()],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellRole {
    Shell,
    TaskManager,
    ProgramManager,
}

impl ShellRole {
    const ALL: [Self; 3] = [Self::Shell, Self::TaskManager, Self::ProgramManager];

    fn published_at(self) -> usize {
        DESKTOP_INFO_AT + desktop_info::SHELL_WINDOWS + self as usize * size_of::<u64>()
    }
}

impl Windows {
    pub(crate) fn new(heap: Heap) -> Self {
        Self {
            all: FxHashMap::default(),
            classes: Classes::default(),
            atoms: Atoms::default(),
            handles: Handles::new(),
            heap,
            menus: Menus::default(),
            root: 0,
            attentions: Attentions::default(),
            procedures: Procedures::default(),
            foreground: 0,
            fineness: Fineness::default(),
            shell: Default::default(),
        }
    }

    pub(crate) fn shell_window(&self) -> u32 {
        self.shell[ShellRole::Shell as usize]
    }

    pub(crate) fn assign_shell_role(
        &mut self,
        shared: &Worlds,
        desktop: &Worlds,
        role: ShellRole,
        handle: u32,
    ) -> bool {
        let current = self.shell[role as usize];
        if role == ShellRole::Shell && handle != 0 && current != 0 && current != handle {
            return false;
        }
        self.shell[role as usize] = handle;
        let at = self.all.get(&handle).map_or(0, |window| window.at as u64);
        shared.put(role.published_at(), at);
        if role == ShellRole::Shell {
            self.restack(desktop, handle, Place::Bottom);
            self.publish_foreground(shared);
        }
        true
    }

    pub(crate) fn shown_foreground(&self) -> u32 {
        match self.foreground {
            0 => self.shell_window(),
            foreground => foreground,
        }
    }

    pub(crate) fn set_foreground(&mut self, shared: &Worlds, window: u32) {
        self.foreground = window;
        self.publish_foreground(shared);
    }

    fn publish_foreground(&self, shared: &Worlds) {
        shared.put(server_info::FOREGROUND, u64::from(self.shown_foreground()));
    }

    pub(crate) fn successor(&self, handle: u32) -> Option<u32> {
        let window = self.all.get(&handle)?;
        let is_shown = |candidate: &u32| {
            self.all
                .get(candidate)
                .is_some_and(|other| other.style & STYLE_VISIBLE != 0)
        };
        let takes_over = |candidate: &u32| {
            let excluded = STYLE_DISABLED | STYLE_MINIMIZED;
            *candidate != handle
                && *candidate != self.shell_window()
                && self.all.get(candidate).is_some_and(|other| {
                    other.thread == window.thread
                        && other.style & (STYLE_VISIBLE | excluded) == STYLE_VISIBLE
                        && other.extended_style & EXTENDED_NO_ACTIVATE == 0
                })
        };
        Some(window.owner)
            .filter(is_shown)
            .or_else(|| self.top_levels().into_iter().find(takes_over))
    }

    pub(crate) fn resolve(&self, handle: u32) -> Option<u32> {
        if handle >> 16 != 0 {
            return self.all.contains_key(&handle).then_some(handle);
        }
        self.all
            .keys()
            .copied()
            .find(|known| known & 0xffff == handle)
    }

    pub(crate) fn create_menu(
        &mut self,
        shared: &Worlds,
        desktop: &Worlds,
        is_popup: bool,
    ) -> Option<u32> {
        self.menus.create(
            (shared, desktop),
            &mut self.handles,
            &mut self.heap,
            is_popup,
        )
    }

    pub(crate) fn destroy_menu(&mut self, shared: &Worlds, menu: u32) -> bool {
        self.menus
            .destroy(shared, &mut self.handles, &mut self.heap, menu)
    }

    pub(crate) fn publish_menu(&mut self, desktop: &Worlds, menu: u32) {
        self.menus.publish(desktop, &mut self.heap, menu);
    }

    pub(crate) fn get(&self, handle: u32) -> Option<&Window> {
        self.all.get(&handle)
    }

    pub(crate) fn get_mut(&mut self, handle: u32) -> Option<&mut Window> {
        self.all.get_mut(&handle)
    }

    pub(crate) fn attention(&self) -> Attention {
        self.attentions.of(current_thread_id())
    }

    pub(crate) fn change_attention<R>(&mut self, change: impl FnOnce(&mut Attention) -> R) -> R {
        self.attentions.change(current_thread_id(), change)
    }

    pub(crate) fn attention_around(&self, handle: u32) -> Attention {
        self.all
            .get(&handle)
            .map(|window| self.attentions.of(window.thread))
            .unwrap_or_default()
    }

    pub(crate) fn told_procedure(
        &mut self,
        shared: &Worlds,
        desktop: &Worlds,
        procedure: Procedure,
        is_ansi: bool,
    ) -> u64 {
        let tables = (&mut self.handles, &mut self.heap);
        self.procedures
            .told((shared, desktop), tables, procedure, is_ansi)
    }

    pub(crate) fn share_input(&mut self, one: u32, other: u32) {
        if let (Some(one), Some(other)) = (self.all.get(&one), self.all.get(&other))
            && !other.is_root()
        {
            self.attentions.attach(one.thread, other.thread);
        }
    }

    pub(crate) fn forget_process(&mut self, shared: &Worlds, desktop: &Worlds, process: u32) {
        self.classes.forget_process(&mut self.heap, process);
        self.procedures.forget_process(&mut self.heap, process);
        for menu in self.handles.of_process(process, HandleKind::Menu) {
            self.destroy_menu(shared, menu);
        }
        for left in self.handles.all_of_process(process) {
            self.handles.remove(shared, left);
        }
        if let Some(root) = self.all.get(&self.root) {
            self.publish(desktop, root.handle);
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Window> {
        self.all.values()
    }

    pub(crate) fn insert(
        &mut self,
        shared: &Worlds,
        desktop: &Worlds,
        new: NewWindow,
    ) -> Option<u32> {
        let class = self.classes.get(new.class)?.clone();
        let at = self.heap.allocate(field::LEN)?;
        desktop.clear(at, field::LEN);
        let handle = self.handles.insert(
            shared,
            HandleKind::Window,
            at as u64,
            new.thread,
            DESKTOP_IDENTITY,
        )?;
        let window = Window {
            handle,
            shown_in: None,
            standing: new.standing,
            app_frame: new.app_frame,
            thread: new.thread,
            process: new.process,
            class: new.class,
            class_at: class.at,
            style: new.style,
            extended_style: new.extended_style,
            instance: new.instance,
            procedure: class.procedure,
            is_ansi: class.is_ansi,
            is_dialog: false,
            state: 0,
            system_menu: 0,
            own_dc: 0,
            function: 0,
            parent: new.parent,
            owner: new.owner,
            children: Vec::new(),
            rect: new.rect,
            client: new.rect,
            normal: new.rect,
            returns_to_maximized: false,
            reshaping: Reshaping::None,
            identifier: new.identifier,
            user_data: 0,
            theme: 0,
            title: new.title,
            title_at: None,
            extra: 0,
            extra_len: class.window_extra,
            update: Region::default(),
            is_painted: false,
            sheet: Sheet::Shared,
            needs_erase: false,
            needs_frame: false,
            needs_paint_message: false,
            stands_for: None,
            scroll_bars: Default::default(),
            pixel_format: None,
            blocks_end: None,
            input_context: 0,
            touch: None,
            gestures: Vec::new(),
            properties: HashMap::new(),
            is_destroyed: false,
            small_icon: 0,
            icon: 0,
            look: Look::default(),
            composition: Composition::default(),
            shown_shape: None,
            help: 0,
            affinity: 0,
            is_hidden_by_owner: false,
            stands_on_desktop: false,
            awaits_size: false,
            world: World::current(),
            dots: self.fineness.dots(World::current()),
            scaling: worlds::context_of_process(self.fineness),
            at,
        };
        self.all.insert(handle, window);
        if let Some(class) = self.classes.get_mut(new.class) {
            class.windows += 1;
        }
        self.publish(desktop, handle);
        self.publish_title(desktop, handle);
        Some(handle)
    }

    pub(crate) fn link(&mut self, desktop: &Worlds, handle: u32) {
        let Some(window) = self.all.get(&handle) else {
            return;
        };
        let (parent, is_child) = (window.parent, window.style & STYLE_CHILD != 0);
        let place = (!is_child).then(|| self.place_in_front(window));
        if let Some(found) = self.all.get_mut(&parent)
            && !found.children.contains(&handle)
        {
            let place = place.unwrap_or(found.children.len());
            found.children.insert(place, handle);
        }
        self.publish_family(desktop, parent);
    }

    fn place_in_front(&self, window: &Window) -> usize {
        if window.parent != self.root || window.extended_style & EXTENDED_TOPMOST != 0 {
            return 0;
        }
        let shell = self.shell_window();
        let mut tops = self.top_levels();
        tops.retain(|&top| top != window.handle);
        let end = { tops.iter().position(|&top| top == shell) }.unwrap_or(tops.len());
        let others: Vec<(usize, &Window)> = { tops[..end].iter().enumerate() }
            .filter_map(|(at, top)| Some((at, self.all.get(top)?)))
            .filter(|(_, other)| other.extended_style & EXTENDED_TOPMOST == 0)
            .collect();
        let in_front = || {
            let mut others = others.iter().map(|(_, other)| *other);
            others.find(|other| other.is_shown())
        };
        let Some(foreground) = self.all.get(&self.foreground).or_else(in_front) else {
            return 0;
        };
        let lead = self.attentions.lead(foreground.thread);
        let is_of_foreground = |thread: u32| self.attentions.lead(thread) == lead;
        let owners = self.owners(window.handle);
        let threads = { owners.iter() }.filter_map(|owner| Some(self.all.get(owner)?.thread));
        if { threads.chain([window.thread, current_thread_id()]) }.any(is_of_foreground) {
            return 0;
        }
        let place = place_in_background(others.iter().map(|(_, other)| {
            if other.thread == window.thread || owners.contains(&other.handle) {
                Kin::Own
            } else if is_of_foreground(other.thread) {
                Kin::Foreground
            } else {
                Kin::Other
            }
        }));
        others.get(place).map_or(end, |(at, _)| *at)
    }

    pub(crate) fn remove(
        &mut self,
        shared: &Worlds,
        desktop: &Worlds,
        handle: u32,
    ) -> Option<Window> {
        let window = self.all.remove(&handle)?;
        if let Some(parent) = self.all.get_mut(&window.parent) {
            parent.children.retain(|&child| child != handle);
        }
        self.publish_family(desktop, window.parent);
        if let Some(class) = self.classes.get_mut(window.class) {
            class.windows -= 1;
        }
        if let Some(title) = window.title_at {
            self.heap.free(title);
        }
        self.handles.remove(shared, handle);
        self.heap.free(window.at);
        for role in ShellRole::ALL {
            if self.shell[role as usize] == handle {
                self.shell[role as usize] = 0;
                shared.put(role.published_at(), 0u64);
            }
        }
        if self.foreground == handle {
            self.foreground = 0;
        }
        self.publish_foreground(shared);
        self.attentions.forget_window(handle);
        Some(window)
    }

    fn publish_family(&self, desktop: &Worlds, parent: u32) {
        let Some(parent) = self.all.get(&parent) else {
            return;
        };
        self.publish(desktop, parent.handle);
        for &child in &parent.children {
            self.publish(desktop, child);
        }
    }

    fn offset_of(&self, handle: u32) -> u64 {
        self.all.get(&handle).map_or(0, |window| window.at as u64)
    }

    pub(crate) fn publish(&self, desktop: &Worlds, handle: u32) {
        let Some(window) = self.all.get(&handle) else {
            return;
        };
        let at = window.at;
        let word = |offset: usize, value: u64| desktop.put(at + offset, value);
        let half = |offset: usize, value: u32| desktop.put(at + offset, value);
        let siblings = self
            .all
            .get(&window.parent)
            .map_or(&[][..], |parent| &parent.children);
        let position = siblings.iter().position(|&sibling| sibling == handle);
        let sibling = |index: Option<usize>| {
            index
                .and_then(|index| siblings.get(index))
                .map_or(0, |&sibling| self.offset_of(sibling))
        };
        let mut state = window.state;
        let [has_vertical, has_horizontal] = frame::scroll_bars(window, window.rect);
        let has_caption = window.style & STYLE_CAPTION == STYLE_CAPTION;
        for (flag, bit) in [
            (has_vertical, field::STATE_VERTICAL_BAR),
            (has_horizontal, field::STATE_HORIZONTAL_BAR),
            (has_caption, field::STATE_CAPTION),
            (window.is_ansi, field::STATE_ANSI),
            (window.is_dialog, field::STATE_DIALOG),
            (handle == self.root, field::STATE_SERVER_PROCEDURE),
        ] {
            if flag {
                state |= u64::from(bit);
            }
        }
        word(field::HANDLE, handle.into());
        word(field::SELF, at as u64);
        word(field::STATE, state);
        half(field::EXTENDED_STYLE, window.extended_style);
        half(field::STYLE, window.style);
        word(field::INSTANCE, window.instance);
        desktop.put(at + field::FUNCTION, window.function);
        word(field::PARENT, self.offset_of(window.parent));
        let child = window.children.first().copied().unwrap_or_default();
        word(field::CHILD, self.offset_of(child));
        word(field::OWNER, self.offset_of(window.owner));
        word(field::NEXT, sibling(position.map(|index| index + 1)));
        word(
            field::PREVIOUS,
            sibling(position.and_then(|index| index.checked_sub(1))),
        );
        for world in World::ALL {
            let desktop = desktop.of(world);
            let carried = |rect| self.fineness.rect(rect, window.world, world);
            desktop.put(at + field::RECT, carried(window.rect));
            desktop.put(at + field::CLIENT, carried(window.client));
            let Dots(dots) = self.fineness.dots(world);
            desktop.put(at + field::DPI, [dots; 2]);
        }
        word(field::PROCEDURE, window.procedure);
        word(field::CLASS, window.class_at as u64);
        word(field::UPDATE, u64::from(!window.update.is_empty()));
        half(field::EXTRA_LEN, window.extra_len);
        word(field::INPUT_CONTEXT, window.input_context);
        word(field::USER_DATA, window.user_data);
        word(field::THEME, window.theme);
        half(field::DPI_CONTEXT, window.scaling);
        word(field::EXTRA, window.extra);
        word(field::IDENTIFIER, window.identifier);
        half(field::BAND, window.standing.band);
        let traits = [
            (window.standing.is_shell_managed, field::TRAIT_SHELL_MANAGED),
            (window.app_frame.is_some(), field::TRAIT_APP_FRAME),
        ];
        let traits = traits.iter().filter(|(has, _)| *has);
        half(field::TRAITS, traits.fold(0, |all, (_, one)| all | one));
        half(field::PROCESS_ID, window.process);
        half(field::THREAD_ID, window.thread);
        let shape = window.shown_shape.as_ref().map_or(0, |(handle, shape)| {
            shape.set(window.shape());
            *handle
        });
        word(field::REGION, shape.into());
        word(field::LAST_ACTIVE, at as u64);
        if window.style & STYLE_CHILD == 0 {
            let menu = self.menus.get(window.identifier as u32);
            word(field::MENU, menu.map_or(0, |menu| menu.at as u64));
        }
        let menu = self.menus.get(window.system_menu);
        word(field::SYSTEM_MENU, menu.map_or(0, |menu| menu.at as u64));
    }

    pub(crate) fn publish_title(&mut self, desktop: &Worlds, handle: u32) {
        let Some(window) = self.all.get_mut(&handle) else {
            return;
        };
        if let Some(old) = window.title_at.take() {
            self.heap.free(old);
        }
        let units: Vec<u16> = window.title.encode_utf16().chain([0]).collect();
        let len = units.len() as u32 * 2;
        let at = window.at;
        window.title_at = self.heap.allocate(len as usize);
        let Some(title_at) = window.title_at else {
            return;
        };
        for (index, unit) in units.into_iter().enumerate() {
            desktop.put(title_at + index * 2, unit);
        }
        desktop.put(at + field::TITLE_LEN, len - 2);
        desktop.put(at + field::TITLE_CAPACITY, len);
        desktop.put(at + field::TITLE, title_at as u64);
    }

    pub(crate) fn around(&self, window: &Window) -> Option<&Window> {
        let around = self.all.get(&window.parent)?;
        (window.style & STYLE_CHILD != 0 || !around.is_root()).then_some(around)
    }

    pub(crate) fn origin_around(&self, window: &Window) -> Point {
        self.around(window)
            .map_or(Point::default(), |around| around.client.origin())
    }

    pub(crate) fn top_level(&self, handle: u32) -> u32 {
        let mut at = handle;
        while let Some(window) = self.all.get(&at) {
            if window.parent == self.root || window.parent == 0 {
                return at;
            }
            at = window.parent;
        }
        at
    }

    pub(crate) fn sheet_of(&self, handle: u32) -> Option<&Window> {
        let mut at = self.all.get(&handle)?;
        while !at.is_apart()
            && at.parent != self.root
            && let Some(parent) = self.all.get(&at.parent)
        {
            at = parent;
        }
        Some(at)
    }

    pub(crate) fn owners(&self, handle: u32) -> Vec<u32> {
        let mut owners = Vec::new();
        let mut at = handle;
        while let Some(window) = self.all.get(&at)
            && window.owner != 0
        {
            at = self.top_level(window.owner);
            if at == handle || owners.contains(&at) {
                break;
            }
            owners.push(at);
        }
        owners
    }

    pub(crate) fn show_windows(&mut self, host: u32, shown: &[ShownWindow]) -> Vec<u32> {
        let place_of = |guest: u32| {
            let shown = shown.iter().find(|shown| shown.window as u32 == guest)?;
            let [x, y] = shown.corner;
            let [left, top, right, bottom] = shown.clip;
            Some(ShownIn {
                window: host,
                corner: Point { x, y },
                clip: Rect::new(left, top, right, bottom),
            })
        };
        let mut changed = Vec::new();
        for guest in self.all.values_mut() {
            let place = place_of(guest.handle);
            let was_here = guest.shown_in.is_some_and(|known| known.window == host);
            if guest.handle != host && (place.is_some() || was_here) && guest.shown_in != place {
                guest.shown_in = place;
                changed.push(guest.handle);
            }
        }
        changed
    }

    fn shift_of_guest(&self, guest: &Window, shown_in: &ShownIn) -> Option<Point> {
        let host = self.all.get(&shown_in.window)?.client;
        Some(Point {
            x: host.left + shown_in.corner.x - guest.rect.left,
            y: host.top + shown_in.corner.y - guest.rect.top,
        })
    }

    pub(crate) fn shown_top(&self, handle: u32) -> (u32, Point) {
        const MOST_DEPTH: usize = 8;
        let mut top = self.top_level(handle);
        let mut shift = Point::default();
        for _ in 0..MOST_DEPTH {
            let place = self.all.get(&top).and_then(|guest| {
                let shown_in = guest.shown_in?;
                Some((shown_in.window, self.shift_of_guest(guest, &shown_in)?))
            });
            let Some((host, by)) = place else {
                break;
            };
            top = self.top_level(host);
            shift = Point {
                x: shift.x + by.x,
                y: shift.y + by.y,
            };
        }
        (top, shift)
    }

    pub(crate) fn is_visible(&self, handle: u32) -> bool {
        let mut at = handle;
        while at != self.root {
            match self.all.get(&at) {
                Some(window) if window.style & STYLE_VISIBLE != 0 => at = window.parent,
                _ => return false,
            }
        }
        true
    }

    pub(crate) fn is_within(&self, handle: u32, ancestor: u32) -> bool {
        let mut at = handle;
        while let Some(window) = self.all.get(&at) {
            if at == ancestor {
                return true;
            }
            at = window.parent;
        }
        false
    }

    pub(crate) fn family(&self, handle: u32) -> Vec<(u32, u32)> {
        let mut found = Vec::new();
        let mut waiting = vec![handle];
        while let Some(handle) = waiting.pop() {
            if let Some(window) = self.all.get(&handle) {
                found.push((handle, window.thread));
                waiting.extend(&window.children);
            }
        }
        found
    }

    pub(crate) fn parts(&self, top: u32) -> Vec<Part> {
        let mut parts = Vec::new();
        let Some(corner) = self.shown_origin(top).map(Point::negated) else {
            return parts;
        };
        let everywhere = Rect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
        let guests: Vec<_> = { self.all.values() }
            .filter_map(|guest| Some((guest, guest.shown_in?)))
            .collect();
        let mut waiting = vec![(top, top, everywhere, true, corner)];
        while let Some((handle, within, around, is_shown, corner)) = waiting.pop() {
            let Some(window) = self.all.get(&handle) else {
                continue;
            };
            if parts.iter().any(|part: &Part| part.window == handle) {
                continue;
            }
            let (rect, client) = (window.rect.offset(corner), window.client.offset(corner));
            let clip = client.intersection(&around);
            let is_visible = is_shown && window.style & STYLE_VISIBLE != 0;
            parts.push(Part {
                window: handle,
                within,
                rect,
                client,
                clip: if window.is_apart() {
                    rect.intersection(&around)
                } else {
                    clip
                },
                is_visible,
                is_painted: window.is_painted,
                overlay: None,
            });
            let children = window.children.iter();
            waiting.extend(children.map(|child| (*child, handle, clip, is_visible, corner)));
            for (guest, shown_in) in &guests {
                if shown_in.window == handle
                    && let Some(by) = self.shift_of_guest(guest, shown_in)
                {
                    let inside = Rect::from_size(0, 0, client.width(), client.height());
                    let seen = shown_in.clip.intersection(&inside);
                    let clip = seen.offset(client.origin()).intersection(&clip);
                    let corner = Point {
                        x: corner.x + by.x,
                        y: corner.y + by.y,
                    };
                    waiting.push((guest.handle, handle, clip, is_visible, corner));
                }
            }
        }
        parts
    }

    pub(crate) fn translate(&mut self, desktop: &Worlds, handle: u32, by: Point) {
        let Some(window) = self.all.get_mut(&handle) else {
            return;
        };
        window.rect = window.rect.offset(by);
        window.client = window.client.offset(by);
        window.normal = window.normal.offset(by);
        window.update.offset(by);
        let children = window.children.clone();
        self.publish(desktop, handle);
        for child in children {
            self.translate(desktop, child, by);
        }
    }

    pub(crate) fn reparent(&mut self, desktop: &Worlds, handle: u32, parent: u32) {
        let Some(window) = self.all.get_mut(&handle) else {
            return;
        };
        let before = std::mem::replace(&mut window.parent, parent);
        if parent == self.root {
            window.sheet = Sheet::Shared;
        }
        if let Some(before) = self.all.get_mut(&before) {
            before.children.retain(|&child| child != handle);
        }
        let mut standing = None;
        if let Some(parent) = self.all.get_mut(&parent) {
            parent.children.insert(0, handle);
            standing = Some(parent.standing);
        }
        let standing = standing.filter(|_| parent != self.root);
        if let (Some(standing), Some(window)) = (standing, self.all.get_mut(&handle)) {
            window.standing = standing;
        }
        self.publish_family(desktop, before);
        self.publish_family(desktop, parent);
    }

    pub(crate) fn restack(
        &mut self,
        desktop: &Worlds,
        handle: u32,
        place: Place,
    ) -> Vec<Overtaking> {
        let shell = self.shell_window();
        let Some(window) = self.all.get(&handle) else {
            return Vec::new();
        };
        let parent = window.parent;
        let Some(mut siblings) = self.all.get(&parent).map(|parent| parent.children.clone()) else {
            return Vec::new();
        };
        let before = siblings.iter().position(|&sibling| sibling == handle);
        siblings.retain(|&sibling| sibling != handle);
        let position = |wanted: u32| siblings.iter().position(|&sibling| sibling == wanted);
        let index = match place {
            _ if handle == shell => siblings.len(),
            Place::Top => self.place_in_front(window),
            Place::Behind(after) if after != shell => position(after).map_or(0, |index| index + 1),
            Place::Bottom | Place::Behind(_) => position(shell).unwrap_or(siblings.len()),
        };
        if before == Some(index) {
            return Vec::new();
        }
        let before = before.filter(|_| parent == self.root).unwrap_or(index);
        let passed = siblings[index.min(before)..index.max(before)].iter().rev();
        let overtaken = passed
            .map(|&other| {
                let (front, behind) = if index < before {
                    (handle, other)
                } else {
                    (other, handle)
                };
                Overtaking { front, behind }
            })
            .collect();
        siblings.insert(index, handle);
        if let Some(around) = self.all.get_mut(&parent) {
            around.children = siblings;
        }
        self.publish_family(desktop, parent);
        overtaken
    }

    pub(crate) fn visible_region(&self, handle: u32, area: Area) -> Region {
        if !self.is_visible(handle) {
            return Region::default();
        }
        let can_be_painted = |window: &&Window| window.sheet != Sheet::Given;
        let Some(window) = self.all.get(&handle).filter(can_be_painted) else {
            return Region::default();
        };
        let mut region = Region::from(match area {
            Area::Window => window.rect,
            Area::Client | Area::ClientWithoutChildren => window.client,
        });
        if window.look.region.is_some() {
            region.intersect_region(&window.shape());
        }
        if area == Area::ClientWithoutChildren {
            for &child in &window.children {
                if let Some(child) = self.all.get(&child)
                    && child.style & STYLE_VISIBLE != 0
                    && !child.is_apart()
                {
                    region.subtract_region(&child.shape());
                }
            }
        }
        let mut at = window;
        while at.parent != self.root && !at.is_apart() {
            let Some(parent) = self.all.get(&at.parent) else {
                break;
            };
            region.clip(&parent.client);
            if parent.look.region.is_some() {
                region.intersect_region(&parent.shape());
            }
            if at.style & STYLE_CLIP_SIBLINGS != 0 {
                for &sibling in &parent.children {
                    if sibling == at.handle {
                        break;
                    }
                    if let Some(sibling) = self.all.get(&sibling)
                        && sibling.style & STYLE_VISIBLE != 0
                        && !sibling.is_apart()
                    {
                        region.subtract_region(&sibling.shape());
                    }
                }
            }
            at = parent;
        }
        if at.extended_style & EXTENDED_NO_BITMAP != 0 {
            return Region::default();
        }
        region
    }

    pub(crate) fn top_levels(&self) -> Vec<u32> {
        self.all
            .get(&self.root)
            .map(|root| root.children.clone())
            .unwrap_or_default()
    }

    pub(crate) fn shown_origin(&self, handle: u32) -> Option<Point> {
        let window = self.all.get(&handle)?;
        let part = frame::shown_part(window);
        Some(Point {
            x: window.rect.left + part.left,
            y: window.rect.top + part.top,
        })
    }

    pub(crate) fn stands_on_desktop(&self, handle: u32) -> bool {
        self.all
            .get(&handle)
            .is_some_and(|window| window.stands_on_desktop && window.is_shown())
    }

    pub(crate) fn under(&self, point: Point) -> Option<u32> {
        let is_hit = |top: &u32| {
            let window = self.all.get(top);
            window.is_some_and(|window| window.is_shown() && window.contains(point))
        };
        let top = self.top_levels().into_iter().find(is_hit)?;
        self.window_at(top, point, &[]).or(Some(top))
    }

    pub(crate) fn window_at(&self, from: u32, point: Point, skipped: &[u32]) -> Option<u32> {
        let mut at = self.all.get(&from)?;
        if at.style & STYLE_DISABLED != 0 {
            return None;
        }
        while at.client.contains(point) {
            let below = at.children.iter().find_map(|child| {
                let child = self.all.get(child)?;
                let is_hit = child.style & (STYLE_VISIBLE | STYLE_DISABLED) == STYLE_VISIBLE
                    && child.contains(point)
                    && !skipped.contains(&child.handle);
                is_hit.then_some(child)
            });
            match below {
                Some(child) => at = child,
                None => break,
            }
        }
        (!skipped.contains(&at.handle)).then_some(at.handle)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Top,
    Bottom,
    Behind(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Area {
    Window,
    Client,
    ClientWithoutChildren,
}
