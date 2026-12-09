use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_types::Choice;
use rikka_web::{NodeReference, Session};

use crate::panel::Panel;
use crate::preferences::Preferences;
use crate::toolbox::Toolbox;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ToolboxKey(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Placement {
    #[default]
    Bottom,
    Right,
    Left,
    Window,
}

impl Placement {
    #[must_use]
    pub fn is_docked(self) -> bool {
        self != Placement::Window
    }

    pub(crate) fn axis(self) -> Axis {
        match self {
            Placement::Bottom | Placement::Window => Axis::Vertical,
            Placement::Right | Placement::Left => Axis::Horizontal,
        }
    }
}

impl Choice for Placement {
    const ALL: &'static [Placement] = &[
        Placement::Bottom,
        Placement::Right,
        Placement::Left,
        Placement::Window,
    ];

    fn slug(self) -> &'static str {
        match self {
            Placement::Bottom => "bottom",
            Placement::Right => "right",
            Placement::Left => "left",
            Placement::Window => "window",
        }
    }
}

pub trait Host {
    fn open_url(&self, key: ToolboxKey, url: &str);
    fn close(&self, key: ToolboxKey);
    fn place(&self, key: ToolboxKey, placement: Placement);
    fn show_profile(&self, key: ToolboxKey, gzipped: String);
    fn preferences(&self) -> Preferences;
    fn set_preferences(&self, preferences: Preferences);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    Toggle,
    Panel(Panel),
    Pick,
    Responsive,
    Inspect(NodeReference),
}

#[derive(State)]
pub struct Dock {
    #[untracked]
    toolboxes: HashMap<ToolboxKey, Toolbox>,
    #[untracked]
    shown: Option<ToolboxKey>,
    #[untracked]
    spare: Toolbox,
    #[untracked]
    host: Rc<dyn Host>,
    members: Revision,
}

impl fmt::Debug for Dock {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Dock")
            .field("toolboxes", &self.toolboxes.len())
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

impl Dock {
    #[must_use]
    pub fn new(host: Rc<dyn Host>) -> Dock {
        Dock {
            toolboxes: HashMap::new(),
            shown: None,
            spare: Toolbox::spare(Rc::clone(&host)),
            host,
            members: Revision::new(),
        }
    }

    pub fn request(&mut self, key: ToolboxKey, page: &Session, request: Request) {
        match request {
            Request::Toggle => match self.toolboxes.contains_key(&key) {
                true => self.close(key),
                false => self.open(key, page, None),
            },
            Request::Panel(panel) => match self.toolboxes.get(&key) {
                Some(toolbox) if toolbox.panel() == panel => self.close(key),
                _ => self.open(key, page, Some(panel)),
            },
            Request::Pick => {
                self.open(key, page, Some(Panel::Inspector));
                if let Some(toolbox) = self.toolboxes.get_mut(&key) {
                    toolbox.toggle_picking();
                }
            }
            Request::Responsive => {
                self.open(key, page, None);
                if let Some(toolbox) = self.toolboxes.get_mut(&key) {
                    toolbox.toggle_responsive();
                }
            }
            Request::Inspect(node) => {
                self.open(key, page, Some(Panel::Inspector));
                if let Some(toolbox) = self.toolboxes.get_mut(&key) {
                    toolbox.inspect_reference(node);
                }
            }
        }
    }

    fn open(&mut self, key: ToolboxKey, page: &Session, panel: Option<Panel>) {
        if let Some(toolbox) = self.toolboxes.get_mut(&key) {
            if let Some(panel) = panel {
                toolbox.select(panel);
            }
            return;
        }
        let mut toolbox = Toolbox::new(key, page.clone(), Rc::clone(&self.host));
        if let Some(panel) = panel {
            toolbox.select(panel);
        }
        toolbox.connect();
        let placement = toolbox.placement();
        self.toolboxes.insert(key, toolbox);
        self.members.changed();
        if placement == Placement::Window {
            self.host.place(key, Placement::Window);
        }
    }

    pub fn close(&mut self, key: ToolboxKey) {
        if let Some(mut toolbox) = self.toolboxes.remove(&key) {
            toolbox.disconnect();
            self.members.changed();
        }
    }

    pub fn take(&mut self, key: ToolboxKey) -> Option<Toolbox> {
        let toolbox = self.toolboxes.remove(&key)?;
        self.members.changed();
        Some(toolbox)
    }

    pub fn adopt(&mut self, mut toolbox: Toolbox) {
        toolbox.rehome();
        self.toolboxes.insert(toolbox.key(), toolbox);
        self.members.changed();
    }

    pub fn show(&mut self, key: Option<ToolboxKey>) {
        if self.shown != key {
            self.shown = key;
            self.members.changed();
        }
    }

    #[must_use]
    pub fn get(&self, key: ToolboxKey) -> Option<&Toolbox> {
        self.members.read();
        self.toolboxes.get(&key)
    }

    #[must_use]
    pub fn contains(&self, key: ToolboxKey) -> bool {
        self.members.read();
        self.toolboxes.contains_key(&key)
    }

    pub fn keys(&self) -> impl Iterator<Item = ToolboxKey> + '_ {
        self.members.read();
        self.toolboxes.keys().copied()
    }

    pub(crate) fn toolbox_mut(&mut self, key: ToolboxKey) -> Option<&mut Toolbox> {
        self.toolboxes.get_mut(&key)
    }

    fn shown(&self) -> Option<&Toolbox> {
        self.members.read();
        self.toolboxes.get(&self.shown?)
    }

    fn shown_or_spare(&self) -> &Toolbox {
        self.shown().unwrap_or(&self.spare)
    }

    fn shown_mut(&mut self) -> &mut Toolbox {
        match self.shown.and_then(|key| self.toolboxes.get_mut(&key)) {
            Some(toolbox) => toolbox,
            None => &mut self.spare,
        }
    }

    fn resized(&mut self, ratio: f32) {
        let toolbox = self.shown_mut();
        let size = match toolbox.placement() {
            Placement::Left => ratio,
            _ => 1.0 - ratio,
        };
        toolbox.set_size(size);
    }
}

fn shown_toolbox(key: ToolboxKey) -> Element {
    scope(
        Dock::shown_mut,
        component(Dock::shown_or_spare, crate::toolbox::view),
    )
    .keyed(("devtools", key.0))
}

#[must_use]
pub fn docked(dock: &Dock, page: Element) -> Element {
    let Some(toolbox) = dock
        .shown()
        .filter(|toolbox| toolbox.placement().is_docked())
    else {
        return page;
    };
    let placement = toolbox.placement();
    let size = toolbox.size();
    let tools = shown_toolbox(toolbox.key());
    let (ratio, first, second) = match placement {
        Placement::Left => (size, tools, page),
        _ => (1.0 - size, page, tools),
    };
    split(placement.axis(), ratio, first, second)
        .on_resize(|dock: &mut Dock, ratio: f32| dock.resized(ratio))
        .fill()
        .any()
}

#[must_use]
pub fn detached(dock: &Dock) -> Element {
    match dock.shown() {
        Some(toolbox) => shown_toolbox(toolbox.key()),
        None => container(spacer())
            .background(palette().background)
            .fill()
            .any(),
    }
}

#[must_use]
pub fn responsive(dock: &Dock, key: ToolboxKey, page: Element) -> Element {
    let Some(viewport) = dock
        .shown()
        .filter(|toolbox| toolbox.key() == key)
        .and_then(|toolbox| toolbox.responsive().viewport())
    else {
        return page;
    };
    column_of([
        scope(
            Dock::shown_mut,
            component(Dock::shown_or_spare, crate::responsive::responsive_bar),
        ),
        container(page.width(viewport.width).height(viewport.height))
            .center()
            .background(palette().surface_variant)
            .fill()
            .any(),
    ])
    .fill()
    .any()
}
