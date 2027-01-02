use super::draw::{
    BORDER, arrange_popup, bar_rect, item_on_screen, key_of, paint_bar, paint_popup, scale,
};
use super::model::Item;
use rikka_sync::Mutex;

use crate::create::{self, Request};
use crate::events::{self, event, object};
use crate::geometry::{Point, Rect};
use crate::input::{WM_LBUTTONDOWN, WM_RBUTTONDOWN};
use crate::messages::{Input, Tracked, WM_MOUSEMOVE, WM_SYSCOMMAND, WM_SYSKEYDOWN, post, send};
use crate::position::{self, NO_ACTIVATE, NO_ORDER, WindowPosition};
use crate::session::Session;
use crate::standing::WantedStanding;
use crate::threads;
use crate::windows::STYLE_POPUP;

const WM_COMMAND: u32 = 0x0111;
const WM_INITMENU: u32 = 0x0116;
const WM_INITMENUPOPUP: u32 = 0x0117;
const WM_MENUSELECT: u32 = 0x011f;
const WM_UNINITMENUPOPUP: u32 = 0x0125;
const WM_ENTERMENULOOP: u32 = 0x0211;
const WM_EXITMENULOOP: u32 = 0x0212;
const WM_KEYDOWN: u32 = 0x0100;

const RETURNS_COMMAND: u32 = 0x0100;
const IS_SILENT: u32 = 0x0080;
const CENTERS: u32 = 0x0004;
const ALIGNS_RIGHT: u32 = 0x0008;
const CENTERS_VERTICALLY: u32 = 0x0010;
const ALIGNS_BOTTOM: u32 = 0x0020;

const STYLE_TOOL: u32 = 0x0000_0080 | 0x0000_0008 | 0x0800_0000;

const KEY_RETURN: u8 = 0x0d;
const KEY_ALT: u8 = 0x12;
const KEY_ESCAPE: u8 = 0x1b;
const KEY_LEFT: u8 = 0x25;
const KEY_UP: u8 = 0x26;
const KEY_RIGHT: u8 = 0x27;
const KEY_DOWN: u8 = 0x28;
const KEY_HOME: u8 = 0x24;
const KEY_END: u8 = 0x23;
const KEY_F10: u8 = 0x79;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Popup {
    pub(crate) menu: u32,
    pub(crate) owner: u32,
    pub(crate) at: Point,
    pub(crate) flags: u32,
}

#[derive(Clone, Copy, Debug)]
struct Level {
    menu: u32,
    window: u32,
    rect: Rect,
    selected: Option<usize>,
}

static OPEN: Mutex<(u32, Vec<Level>)> = Mutex::new((0, Vec::new()));

#[derive(Clone, Copy, Debug)]
pub(crate) struct OpenEntry {
    pub(crate) owner: u32,
    pub(crate) menu: u32,
    pub(crate) index: usize,
    pub(crate) area: Rect,
}

pub(crate) fn open_entry_at(session: &Session, point: Point) -> Option<OpenEntry> {
    let (owner, levels) = OPEN.lock().clone();
    let mut levels = levels.iter().rev();
    let level = levels.find(|level| level.rect.contains(point))?;
    let windows = session.windows.lock();
    let items = &windows.menus.get(level.menu)?.items;
    let mut areas = items
        .iter()
        .map(|item| item.rect.offset(level.rect.origin()))
        .enumerate();
    let (index, area) = areas.find(|(_, area)| area.contains(point))?;
    Some(OpenEntry {
        owner,
        menu: level.menu,
        index,
        area,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Cancelled,
    Chosen(u32),
}

struct Tracker<'a> {
    session: &'a Session,
    owner: u32,
    is_silent: bool,
    bar: Option<(u32, Option<usize>)>,
    levels: Vec<Level>,
    is_first_press: bool,
}

fn menu_class(session: &Session) -> Option<crate::classes::ClassId> {
    session.menu_class()
}

impl Tracker<'_> {
    fn items(&self, menu: u32) -> Vec<Item> {
        let windows = self.session.windows.lock();
        windows
            .menus
            .get(menu)
            .map(|menu| menu.items.clone())
            .unwrap_or_default()
    }

    fn notify(&self, number: u32, wide: u64, long: u64) {
        if !self.is_silent {
            send(self.session, self.owner, number, wide, long);
        }
    }

    fn open(&mut self, menu: u32, index: usize, at: Point, flags: u32) {
        self.notify(WM_INITMENUPOPUP, menu.into(), index as u64);
        let (width, height) = arrange_popup(self.session, self.owner, menu);
        if width == 0 {
            return;
        }
        let mut corner = at;
        if flags & CENTERS != 0 {
            corner.x -= width / 2;
        } else if flags & ALIGNS_RIGHT != 0 {
            corner.x -= width;
        }
        if flags & CENTERS_VERTICALLY != 0 {
            corner.y -= height / 2;
        } else if flags & ALIGNS_BOTTOM != 0 {
            corner.y -= height;
        }
        let rect = Rect::from_size(corner.x, corner.y, width, height);
        let Some(class) = menu_class(self.session) else {
            return;
        };
        let request = Request {
            standing: WantedStanding::default(),
            app_frame: None,
            class,
            class_name: "#32768".to_owned(),
            title: None,
            style: STYLE_POPUP,
            extended_style: STYLE_TOOL,
            x: rect.left,
            y: rect.top,
            width,
            height,
            parent: self.owner.into(),
            menu: 0,
            instance: 0,
            parameter: 0,
        };
        let Ok(window) = create::create(self.session, request) else {
            return;
        };
        let place = WindowPosition {
            x: rect.left,
            y: rect.top,
            width,
            height,
            flags: position::SHOW | NO_ACTIVATE | NO_ORDER,
            ..WindowPosition::default()
        };
        position::set(self.session, window, place, None);
        crate::paint::validate(self.session, window, None);
        self.levels.push(Level {
            menu,
            window,
            rect,
            selected: None,
        });
        *OPEN.lock() = (self.owner, self.levels.clone());
        self.paint(self.levels.len() - 1);
        events::raise(self.session, event::POPUP_BEGAN, window, object::CLIENT);
    }

    fn paint(&self, level: usize) {
        if let Some(level) = self.levels.get(level) {
            paint_popup(
                self.session,
                self.owner,
                level.window,
                level.menu,
                level.selected,
            );
            self.session.display.flush();
        }
    }

    fn close_from(&mut self, level: usize) {
        OPEN.lock().1.truncate(level);
        while self.levels.len() > level {
            if let Some(closed) = self.levels.pop() {
                create::destroy(self.session, closed.window);
                events::raise(
                    self.session,
                    event::POPUP_ENDED,
                    closed.window,
                    object::CLIENT,
                );
                self.notify(WM_UNINITMENUPOPUP, closed.menu.into(), 0);
            }
        }
    }

    fn select(&mut self, level: usize, index: Option<usize>) {
        let Some(present) = self.levels.get_mut(level) else {
            return;
        };
        if present.selected == index {
            return;
        }
        present.selected = index;
        let menu = present.menu;
        self.close_from(level + 1);
        self.paint(level);
        let Some(index) = index else {
            return;
        };
        if let Some(item) = self.items(menu).get(index) {
            const IS_POPUP: u64 = 0x10;
            const IS_HILITED: u64 = 0x80;
            let (number, flags) = if item.submenu != 0 {
                (index as u64, IS_POPUP | IS_HILITED)
            } else {
                (u64::from(item.identifier) & 0xffff, IS_HILITED)
            };
            let flags = flags | u64::from(item.state & 0xffff) | u64::from(item.kind & 0xffff);
            self.notify(WM_MENUSELECT, number | flags << 16, menu.into());
        }
    }

    fn open_selected(&mut self, level: usize, selects_first: bool) {
        let Some(present) = self.levels.get(level).copied() else {
            return;
        };
        if self.levels.len() > level + 1 {
            return;
        }
        let items = self.items(present.menu);
        let Some((index, item)) = present
            .selected
            .and_then(|index| Some((index, items.get(index)?)))
        else {
            return;
        };
        if item.submenu == 0 || !item.is_enabled() {
            return;
        }
        let at = Point {
            x: present.rect.left + scale(BORDER) + item.rect.right - 2,
            y: present.rect.top + item.rect.top,
        };
        self.open(item.submenu, index, at, 0);
        if selects_first {
            self.step(level + 1, 1);
        }
    }

    fn step(&mut self, level: usize, by: isize) {
        let Some(present) = self.levels.get(level).copied() else {
            return;
        };
        let items = self.items(present.menu);
        let count = items.len() as isize;
        if count == 0 {
            return;
        }
        let mut at = match (present.selected, by > 0) {
            (Some(index), _) => index as isize,
            (None, true) => -1,
            (None, false) => count,
        };
        for _ in 0..count {
            at = (at + by).rem_euclid(count);
            if !items[at as usize].is_separator() {
                self.select(level, Some(at as usize));
                return;
            }
        }
    }

    fn open_bar(&mut self, index: usize, selects_first: bool) -> Option<Outcome> {
        let (window, _) = self.bar?;
        self.close_from(0);
        self.bar = Some((window, Some(index)));
        paint_bar(self.session, window, Some(index));
        let (menu, _) = bar_rect(self.session, window)?;
        let item = self.items(menu).get(index).cloned()?;
        if item.submenu == 0 {
            return (item.is_enabled() && !selects_first)
                .then_some(Outcome::Chosen(item.identifier));
        }
        let rect = item_on_screen(self.session, window, index)?;
        let at = Point {
            x: rect.left,
            y: rect.bottom,
        };
        self.open(item.submenu, index, at, 0);
        if selects_first {
            self.step(0, 1);
        }
        None
    }

    fn step_bar(&mut self, by: isize) -> Option<Outcome> {
        let (window, open) = self.bar?;
        let (menu, _) = bar_rect(self.session, window)?;
        let count = self.items(menu).len() as isize;
        if count == 0 {
            return None;
        }
        let next = (open.unwrap_or_default() as isize + by).rem_euclid(count);
        self.open_bar(next as usize, true)
    }

    fn level_at(&self, point: Point) -> Option<usize> {
        self.levels
            .iter()
            .rposition(|level| level.rect.contains(point))
    }

    fn item_at(&self, level: usize, point: Point) -> Option<usize> {
        let level = &self.levels[level];
        let inside = Point {
            x: point.x - level.rect.left - BORDER,
            y: point.y - level.rect.top - BORDER,
        };
        self.items(level.menu)
            .iter()
            .position(|item| item.rect.contains(inside) && !item.is_separator())
    }

    fn bar_item_at(&self, point: Point) -> Option<usize> {
        let (window, _) = self.bar?;
        let (menu, _) = bar_rect(self.session, window)?;
        (0..self.items(menu).len()).find(|&index| {
            item_on_screen(self.session, window, index).is_some_and(|rect| rect.contains(point))
        })
    }

    fn choose(&self, level: usize) -> Option<Outcome> {
        let present = self.levels.get(level)?;
        let items = self.items(present.menu);
        let item = items.get(present.selected?)?;
        (item.is_enabled() && item.submenu == 0).then_some(Outcome::Chosen(item.identifier))
    }

    fn pointed(&mut self, number: u32, point: Point) -> Option<Outcome> {
        let is_press = matches!(number, WM_LBUTTONDOWN | WM_RBUTTONDOWN);
        let is_release = matches!(number, 0x0202 | 0x0205);
        if let Some(level) = self.level_at(point) {
            let index = self.item_at(level, point);
            self.select(level, index);
            self.open_selected(level, false);
            if is_release && !self.is_first_press {
                return self.choose(level);
            }
            if is_press || number == WM_MOUSEMOVE {
                self.is_first_press = false;
            }
            return None;
        }
        if let Some(index) = self.bar_item_at(point) {
            let is_open = matches!(self.bar, Some((_, Some(open))) if open == index);
            if is_press && is_open {
                return Some(Outcome::Cancelled);
            }
            if !is_open && !is_release {
                return self.open_bar(index, false);
            }
            if is_release {
                self.is_first_press = false;
            }
            return None;
        }
        if is_press {
            return Some(Outcome::Cancelled);
        }
        if is_release {
            self.is_first_press = false;
        }
        None
    }

    fn pressed(&mut self, key: u8) -> Option<Outcome> {
        let last = self.levels.len().checked_sub(1);
        match (key, last) {
            (KEY_ESCAPE, Some(last)) if last > 0 => self.close_from(last),
            (KEY_ESCAPE | KEY_ALT | KEY_F10, _) => return Some(Outcome::Cancelled),
            (KEY_DOWN, Some(last)) => self.step(last, 1),
            (KEY_UP, Some(last)) => self.step(last, -1),
            (KEY_HOME, Some(last)) => {
                self.select(last, None);
                self.step(last, 1);
            }
            (KEY_END, Some(last)) => {
                self.select(last, None);
                self.step(last, -1);
            }
            (KEY_DOWN | KEY_UP | KEY_RETURN, None) => {
                if let Some((_, Some(open))) = self.bar {
                    return self.open_bar(open, key != KEY_RETURN);
                }
            }
            (KEY_RIGHT, last) => {
                let before = self.levels.len();
                if let Some(last) = last {
                    self.open_selected(last, true);
                }
                if self.levels.len() == before {
                    return self.step_bar(1);
                }
            }
            (KEY_LEFT, Some(last)) if last > 0 => self.close_from(last),
            (KEY_LEFT, _) => return self.step_bar(-1),
            (KEY_RETURN, Some(last)) => {
                if let Some(outcome) = self.choose(last) {
                    return Some(outcome);
                }
                self.open_selected(last, true);
            }
            (key, _) => return self.typed(key),
        }
        None
    }

    fn typed(&mut self, key: u8) -> Option<Outcome> {
        let letter = char::from(key).to_ascii_lowercase();
        match self.levels.len().checked_sub(1) {
            Some(last) => {
                let items = self.items(self.levels[last].menu);
                let index = items
                    .iter()
                    .position(|item| item.is_enabled() && key_of(item) == Some(letter))?;
                self.select(last, Some(index));
                if items[index].submenu != 0 {
                    self.open_selected(last, true);
                    return None;
                }
                self.choose(last)
            }
            None => {
                let (window, _) = self.bar?;
                let (menu, _) = bar_rect(self.session, window)?;
                let index = self
                    .items(menu)
                    .iter()
                    .position(|item| key_of(item) == Some(letter))?;
                self.open_bar(index, true)
            }
        }
    }

    fn run(&mut self) -> Outcome {
        let Ok(thread) = threads::current(self.session) else {
            return Outcome::Cancelled;
        };
        thread.is_menu_ended(false);
        loop {
            let outcome = match thread.queue.wait_while_tracking(self.session) {
                Ok(Tracked::Input(Input::Mouse { number, point, .. })) => {
                    self.pointed(number, point)
                }
                Ok(Tracked::Input(Input::Contact(told))) => told
                    .as_mouse()
                    .and_then(|(number, point)| self.pointed(number, point)),
                Ok(Tracked::Input(Input::Key { number, key, .. })) => {
                    if matches!(number, WM_KEYDOWN | WM_SYSKEYDOWN) {
                        self.pressed(key)
                    } else {
                        None
                    }
                }
                Ok(
                    Tracked::Input(Input::PointerLeft | Input::Raw { .. } | Input::Turn { .. })
                    | Tracked::Other,
                ) => None,
                Ok(Tracked::Quit) | Err(_) => Some(Outcome::Cancelled),
            };
            if let Some(outcome) = outcome {
                return outcome;
            }
            let has_focus = {
                let windows = self.session.windows.lock();
                windows.attention().active != 0 && windows.get(self.owner).is_some()
            };
            if !has_focus || thread.is_menu_ended(false) {
                return Outcome::Cancelled;
            }
        }
    }

    fn begin(&self, is_popup: bool) {
        self.notify(WM_ENTERMENULOOP, is_popup.into(), 0);
        events::raise(self.session, event::MENU_BEGAN, self.owner, object::WINDOW);
    }

    fn finish(&mut self, menu: u32, is_popup: bool) {
        self.close_from(0);
        if let Some((window, _)) = self.bar {
            paint_bar(self.session, window, None);
        }
        const CLOSED: u64 = 0xffff << 16;
        self.notify(WM_MENUSELECT, CLOSED, 0);
        self.notify(WM_EXITMENULOOP, is_popup.into(), 0);
        events::raise(self.session, event::MENU_ENDED, self.owner, object::WINDOW);
        let _ = menu;
    }
}

pub(crate) fn track_popup(session: &Session, popup: Popup) -> u32 {
    let mut tracker = Tracker {
        session,
        owner: popup.owner,
        is_silent: popup.flags & IS_SILENT != 0,
        bar: None,
        levels: Vec::new(),
        is_first_press: false,
    };
    const ANYWHERE: i32 = 0;
    let arrow = session.cursors.for_hit(session, ANYWHERE);
    session.cursors.select(session, arrow);
    tracker.begin(true);
    tracker.notify(WM_INITMENU, popup.menu.into(), 0);
    tracker.open(popup.menu, 0, popup.at, popup.flags);
    if tracker.levels.is_empty() {
        tracker.finish(popup.menu, true);
        return 0;
    }
    let outcome = tracker.run();
    tracker.finish(popup.menu, true);
    let returns = popup.flags & RETURNS_COMMAND != 0;
    match outcome {
        Outcome::Chosen(command) if returns => command,
        Outcome::Chosen(command) => {
            post(session, popup.owner, WM_COMMAND, command.into(), 0);
            1
        }
        Outcome::Cancelled => u32::from(!returns),
    }
}

fn bar_tracker(session: &Session, window: u32, is_pressed: bool) -> Tracker<'_> {
    Tracker {
        session,
        owner: window,
        is_silent: false,
        bar: Some((window, None)),
        levels: Vec::new(),
        is_first_press: is_pressed,
    }
}

fn follow_bar(mut tracker: Tracker<'_>, index: usize, selects_first: bool) {
    let (session, window) = (tracker.session, tracker.owner);
    let Some((menu, _)) = bar_rect(session, window) else {
        return;
    };
    tracker.begin(false);
    tracker.notify(WM_INITMENU, menu.into(), 0);
    let outcome = tracker
        .open_bar(index, selects_first)
        .unwrap_or_else(|| tracker.run());
    tracker.finish(menu, false);
    if let Outcome::Chosen(command) = outcome {
        post(session, window, WM_COMMAND, command.into(), 0);
    }
}

pub(crate) fn track_bar(session: &Session, window: u32, point: Point) {
    let tracker = bar_tracker(session, window, true);
    if let Some(index) = tracker.bar_item_at(point) {
        follow_bar(tracker, index, false);
    }
}

pub(crate) fn open_by_key(session: &Session, window: u32, letter: u64) {
    let tracker = bar_tracker(session, window, false);
    let Some((menu, _)) = bar_rect(session, window) else {
        return;
    };
    let items = tracker.items(menu);
    if items.is_empty() {
        return;
    }
    if letter == 0 {
        paint_bar(session, window, Some(0));
        let mut tracker = tracker;
        tracker.bar = Some((window, Some(0)));
        tracker.begin(false);
        tracker.notify(WM_INITMENU, menu.into(), 0);
        let outcome = tracker.run();
        tracker.finish(menu, false);
        if let Outcome::Chosen(command) = outcome {
            post(session, window, WM_COMMAND, command.into(), 0);
        }
        return;
    }
    let wanted = char::from_u32(letter as u32).and_then(|letter| letter.to_lowercase().next());
    let found = items.iter().position(|item| key_of(item) == wanted);
    if let Some(index) = found {
        follow_bar(tracker, index, true);
    } else {
        tracing::debug!(letter, command = WM_SYSCOMMAND, "no menu for key");
    }
}

pub(crate) fn end(session: &Session) {
    if let Ok(thread) = threads::current(session) {
        thread.is_menu_ended(true);
        thread.queue.wake();
    }
}
