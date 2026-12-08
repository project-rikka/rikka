mod button;
mod fit;
mod group;
mod item;
mod menu;
mod slot;

use std::cell::RefCell;

use rikka_symbols::MaterialSymbol;
use rikka_ui::{
    Align, Arranged, Behavior, Element, Inset, Layout, Length, Space, Style, Styled, Tooltip, View,
    Widget, hash_of, tr,
};

use crate::blocks::container::container;
use crate::blocks::flex::row_of;
use crate::control::ControlSize;
use crate::media::icon::icon;
use crate::navigation::menu::{MenuItem, menu_separator};
use crate::navigation::menu_button::menu_button;
use crate::navigation::toolbar::fit::{Fit, ItemWidth, Measure, Room};
use crate::navigation::toolbar::menu::tool_glyph;
use crate::navigation::toolbar::slot::{Placement, Slot, divider_space};

pub use button::{ToolButton, tool_button};
pub use group::{ToolGroup, ToolPriority, tool_group};
pub use item::{ToolItem, tool_item};
pub use menu::{ToolMenu, tool_menu};

const CONTENT: u8 = 0;

#[must_use]
pub struct Toolbar {
    entries: Vec<Entry>,
    seats: Vec<Seat>,
    contents: RefCell<Option<Vec<Option<Element>>>>,
    divided: bool,
    gap: f32,
    padding: Inset,
    size: ControlSize,
    style: Style,
}

enum Entry {
    Group {
        priority: ToolPriority,
        gap: Option<f32>,
        overflow: Vec<MenuItem>,
        key: Option<u64>,
    },
    Flexible {
        least: f32,
    },
    Spacer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Form {
    Full,
    Compact,
}

#[derive(Clone, Copy, Debug)]
struct Seat {
    entry: usize,
    item: usize,
    form: Form,
    compactable: bool,
}

pub fn toolbar() -> Toolbar {
    Toolbar {
        entries: Vec::new(),
        seats: Vec::new(),
        contents: RefCell::new(Some(Vec::new())),
        divided: false,
        gap: Space::SNUG.px(),
        padding: Inset::xy(Space::SNUG, Space::TIGHT),
        size: ControlSize::Small,
        style: Style::default(),
    }
}

impl Toolbar {
    pub fn group(self, group: ToolGroup) -> Self {
        if group.items.is_empty() {
            return self;
        }
        let entry = self.entries.len();
        let mut overflow = Vec::new();
        let mut content = Vec::with_capacity(group.items.len());
        let mut seats = Vec::with_capacity(group.items.len());
        for (item, tool) in group.items.into_iter().enumerate() {
            overflow.extend(tool.overflow);
            let compactable = tool.compact.is_some();
            let seat = |form| Seat {
                entry,
                item,
                form,
                compactable,
            };
            content.push(Some(holder(tool.content)));
            seats.push(seat(Form::Full));
            if let Some(compact) = tool.compact {
                content.push(Some(holder(compact)));
                seats.push(seat(Form::Compact));
            }
        }
        self.push(
            Entry::Group {
                priority: group.priority,
                gap: group.gap,
                overflow,
                key: group.key,
            },
            seats,
            content,
        )
    }

    pub fn spacer(self) -> Self {
        let seat = self.lone_seat();
        self.push(Entry::Spacer, vec![seat], vec![None])
    }

    pub fn flexible(self, content: impl View, least: f32) -> Self {
        let content = row_of([content.build()])
            .align_items(Align::Center)
            .fill_width()
            .build();
        let seat = self.lone_seat();
        self.push(Entry::Flexible { least }, vec![seat], vec![Some(content)])
    }

    pub fn divided(mut self) -> Self {
        self.divided = true;
        self
    }

    pub fn gap(mut self, gap: impl Into<Space>) -> Self {
        self.gap = gap.into().px();
        self
    }

    pub fn padding(mut self, padding: impl Into<Inset>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    fn lone_seat(&self) -> Seat {
        Seat {
            entry: self.entries.len(),
            item: 0,
            form: Form::Full,
            compactable: false,
        }
    }

    fn push(mut self, entry: Entry, seats: Vec<Seat>, content: Vec<Option<Element>>) -> Self {
        self.entries.push(entry);
        self.seats.extend(seats);
        self.contents
            .get_mut()
            .as_mut()
            .expect("contents are taken only by build")
            .extend(content);
        self
    }

    fn groups(&self) -> Vec<bool> {
        self.entries
            .iter()
            .map(|entry| matches!(entry, Entry::Group { .. }))
            .collect()
    }

    fn divider(&self) -> Option<f32> {
        self.divided.then(|| divider_space(self.gap))
    }

    fn group_gap(&self, gap: Option<f32>) -> f32 {
        gap.unwrap_or(self.gap)
    }

    fn placement(&self, seat: Seat, state: &ToolbarState, last: &mut Option<usize>) -> Placement {
        if !seat.shows(state.fits[seat.entry]) {
            return Placement::Offstage {
                x: state.offstage_x,
            };
        }
        let entry = &self.entries[seat.entry];
        let (lead, rule) = match (*last, entry) {
            (None, _) => (0.0, None),
            (Some(previous), Entry::Group { gap, .. }) if previous == seat.entry => {
                (self.group_gap(*gap), None)
            }
            (Some(_), _) if state.divided[seat.entry] => {
                (self.gap + divider_space(self.gap), Some(self.gap))
            }
            (Some(_), _) => (self.gap, None),
        };
        *last = Some(seat.entry);
        match entry {
            Entry::Group { .. } => Placement::Fixed { lead, rule },
            Entry::Flexible { least } => Placement::Flexible {
                least: *least,
                lead,
            },
            Entry::Spacer => Placement::Flexible { least: 0.0, lead },
        }
    }

    fn offstage(&self, fits: &[Fit]) -> bool {
        fits.contains(&Fit::Hidden) || self.seats.iter().any(|seat| seat.form == Form::Compact)
    }

    fn room(&self, room: f32) -> Room {
        Room {
            inner: (room - self.padding.horizontal()).max(0.0),
            gap: self.gap,
            divider: self.divider(),
            more: self.size.height(),
        }
    }

    fn reprioritized(&self, measures: &[Measure]) -> bool {
        measures.len() == self.entries.len()
            && self
                .entries
                .iter()
                .zip(measures)
                .any(|(entry, measure)| match (entry, measure) {
                    (Entry::Group { priority, .. }, Measure::Group { priority: was, .. }) => {
                        priority != was
                    }
                    _ => false,
                })
    }

    fn measures(&self, measures: &[Measure]) -> Vec<Measure> {
        self.entries
            .iter()
            .zip(measures)
            .map(|(entry, measure)| match (entry, measure) {
                (
                    Entry::Group { priority, .. },
                    Measure::Group {
                        items,
                        gap,
                        overflows,
                        ..
                    },
                ) => Measure::Group {
                    items: items.clone(),
                    gap: *gap,
                    priority: *priority,
                    overflows: *overflows,
                },
                (_, measure) => measure.clone(),
            })
            .collect()
    }

    fn overflow(&self, fits: &[Fit]) -> Vec<MenuItem> {
        let mut items = Vec::new();
        for (entry, _) in self
            .entries
            .iter()
            .zip(fits)
            .filter(|(_, fit)| **fit == Fit::Hidden)
        {
            if let Entry::Group { overflow, .. } = entry
                && !overflow.is_empty()
            {
                items.push(menu_separator());
                items.extend(overflow.iter().cloned());
            }
        }
        items
    }
}

#[derive(Debug, Default)]
#[doc(hidden)]
pub struct ToolbarState {
    fits: Vec<Fit>,
    divided: Vec<bool>,
    room: f32,
    offstage_x: f32,
    measures: Vec<Measure>,
    leads: Vec<f32>,
    slots: Option<Vec<u64>>,
}

impl Widget for Toolbar {
    type State = ToolbarState;

    const ARRANGES: bool = true;

    fn layout(&self) -> Layout {
        Layout::row()
            .align_items(Align::Center)
            .padding(self.padding)
            .size(Length::FILL, Length::HUG)
            .min_width(Length::px(0.0))
            .with(&self.style)
    }

    fn behavior(&self, _state: &ToolbarState) -> Behavior {
        Behavior::CLIPS
    }

    fn build(&self, state: &mut ToolbarState) -> Vec<Element> {
        if state.fits.len() != self.entries.len() {
            state.fits = vec![Fit::Full; self.entries.len()];
        }
        if self.reprioritized(&state.measures) {
            state.measures = self.measures(&state.measures);
            state.fits = fit::fit(&state.measures, &self.room(state.room));
        }
        state.divided = fit::divided(&self.groups(), &state.fits, self.divided);
        state.offstage_x = state.room;
        let mut fresh = self.contents.borrow_mut().take().map(Vec::into_iter);
        let mut children = Vec::with_capacity(self.seats.len() + 1);
        let mut slots = Vec::with_capacity(self.seats.len());
        let mut leads = Vec::with_capacity(self.seats.len());
        let mut last = None;
        for &seat in &self.seats {
            let content = fresh
                .as_mut()
                .and_then(|fresh| fresh.next().expect("one content per slot"));
            let placement = self.placement(seat, state, &mut last);
            leads.push(placement.lead());
            let entry = &self.entries[seat.entry];
            let child = match entry {
                Entry::Spacer => None,
                Entry::Group { .. } | Entry::Flexible { .. } => {
                    Some(content.map_or_else(|| Element::retained(CONTENT), |c| c.keyed(CONTENT)))
                }
            };
            let (key, named) = match entry {
                Entry::Group { key: Some(key), .. } => {
                    (hash_of(("group", *key, seat.item, seat.form)), true)
                }
                _ => (hash_of(("slot", seat.entry, seat.item, seat.form)), false),
            };
            let arriving = named
                && state
                    .slots
                    .as_ref()
                    .is_some_and(|known| !known.contains(&key));
            slots.push(key);
            let slot = Element::with_children(
                Slot {
                    placement,
                    arriving,
                },
                child.into_iter().collect(),
            );
            children.push(slot.keyed(key));
        }
        state.slots = Some(slots);
        state.leads = leads;
        let items = self.overflow(&state.fits);
        if !items.is_empty() {
            let glyph = icon(MaterialSymbol::MORE_HORIZ).extent(Length::px(tool_glyph(self.size)));
            let more = menu_button(glyph, move || items.clone())
                .ghost()
                .icon_only()
                .focusless()
                .align_end()
                .control_size(self.size)
                .tooltip(Tooltip::new(tr!("widgets.toolbar.more")));
            let lead = match last {
                Some(_) => self.gap,
                None => 0.0,
            };
            children.push(
                container(more)
                    .padding(Inset::exact(0.0, 0.0, 0.0, lead))
                    .build()
                    .keyed("more"),
            );
        }
        children
    }

    fn arranged(&self, state: &mut ToolbarState, arranged: Arranged<'_>) -> bool {
        let room = arranged.room().width();
        let mut laid: Vec<Measure> = self
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Group {
                    priority,
                    gap,
                    overflow,
                    ..
                } => Measure::Group {
                    items: Vec::new(),
                    gap: self.group_gap(*gap),
                    priority: *priority,
                    overflows: !overflow.is_empty(),
                },
                Entry::Flexible { least } => Measure::Flexible { least: *least },
                Entry::Spacer => Measure::Flexible { least: 0.0 },
            })
            .collect();
        for (index, seat) in self.seats.iter().enumerate() {
            let Measure::Group { items, .. } = &mut laid[seat.entry] else {
                continue;
            };
            let width = arranged.child_rect(index).map_or(0.0, |rect| rect.width())
                - state.leads.get(index).copied().unwrap_or_default();
            match (seat.form, items.last_mut()) {
                (Form::Compact, Some(item)) => item.compact = Some(width),
                _ => items.push(ItemWidth {
                    full: width,
                    compact: None,
                }),
            }
        }
        let fits = fit::fit(&laid, &self.room(room));
        let moved = room > state.offstage_x && self.offstage(&fits);
        let changed = fits != state.fits || moved;
        state.fits = fits;
        state.room = room;
        state.measures = laid;
        changed
    }
}

impl Seat {
    fn shows(self, fit: Fit) -> bool {
        match fit {
            Fit::Hidden => false,
            Fit::Compact if self.compactable => self.form == Form::Compact,
            Fit::Full | Fit::Compact => self.form == Form::Full,
        }
    }
}

fn holder(content: Element) -> Element {
    row_of([content]).align_items(Align::Center).build()
}

impl View for Toolbar {
    fn build(self) -> Element {
        Element::new(self)
    }
}

impl Styled for Toolbar {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl std::fmt::Debug for Toolbar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Toolbar")
            .field("entries", &self.entries.len())
            .finish_non_exhaustive()
    }
}
