use rikka_nt_abi::Plain;

use crate::default;
use crate::frame;
use crate::gdi::Target;
use crate::geometry::{Rect, Region};
use crate::messages::{WM_ERASEBKGND, WM_NCPAINT, WM_PAINT, send};
use crate::session::Session;
use crate::windows::{
    Area, EXTENDED_TRANSPARENT, STYLE_CHILD, STYLE_CLIP_CHILDREN, STYLE_VISIBLE, Window, Windows,
};

pub(crate) const REDRAW_INVALIDATE: u32 = 0x0001;
const REDRAW_INTERNAL: u32 = 0x0002;
pub(crate) const REDRAW_ERASE: u32 = 0x0004;
const REDRAW_VALIDATE: u32 = 0x0008;
const REDRAW_NO_ERASE: u32 = 0x0020;
const REDRAW_NO_CHILDREN: u32 = 0x0040;
const REDRAW_ALL_CHILDREN: u32 = 0x0080;
const REDRAW_NOW: u32 = 0x0100;
const REDRAW_ERASE_NOW: u32 = 0x0200;
const REDRAW_FRAME: u32 = 0x0400;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct Paint {
    pub(crate) dc: u64,
    pub(crate) needs_erase: u32,
    pub(crate) area: Rect,
    pub(crate) reserved: [u32; 10],
    pub(crate) padding: u32,
}

unsafe impl Plain for Paint {}

pub(crate) fn invalidate(
    session: &Session,
    window: u32,
    region: Region,
    erases: bool,
    with_children: bool,
) {
    let mut threads = Vec::new();
    {
        let mut windows = session.windows.lock();
        let mut waiting = vec![(window, region)];
        while let Some((handle, region)) = waiting.pop() {
            let Some(target) = windows.get_mut(handle) else {
                continue;
            };
            if target.style & STYLE_VISIBLE == 0 && handle != window {
                continue;
            }
            let mut own = region;
            own.clip(&target.rect);
            if own.is_empty() {
                continue;
            }
            let children = target.children.clone();
            let client = target.client;
            let mut outside = own.clone();
            outside.subtract(&client);
            target.needs_frame |= !outside.is_empty() && target.rect != client;
            target.needs_erase |= erases;
            own.clip(&client);
            let mut inside = own.clone();
            if target.style & STYLE_CLIP_CHILDREN != 0 {
                let covers: Vec<Rect> = children
                    .iter()
                    .filter_map(|child| windows.get(*child))
                    .filter(|child| child.style & STYLE_VISIBLE != 0)
                    .map(|child| child.rect)
                    .collect();
                for cover in covers {
                    inside.subtract(&cover);
                }
            }
            if let Some(target) = windows.get_mut(handle) {
                target.update.add_region(&inside);
                threads.push(target.thread);
            }
            windows.publish(&session.desktop, handle);
            if with_children {
                waiting.extend(children.into_iter().map(|child| (child, own.clone())));
            }
        }
    }
    threads.dedup();
    for thread in threads {
        if let Some(thread) = session.threads.get(thread) {
            thread.queue.want_paint();
        }
    }
}

pub(crate) fn validate(session: &Session, handle: u32, region: Option<&Region>) {
    let mut windows = session.windows.lock();
    if let Some(window) = windows.get_mut(handle) {
        match region {
            Some(region) => window.update.subtract_region(region),
            None => window.update = Region::default(),
        }
        if window.update.is_empty() {
            window.needs_erase = false;
        }
        windows.publish(&session.desktop, handle);
    }
}

fn find_of_thread(
    session: &Session,
    thread: u32,
    mut is_wanted: impl FnMut(u32, &Window) -> bool,
) -> Option<u32> {
    let windows = session.windows.lock();
    let mut waiting = vec![session.root()];
    while let Some(handle) = waiting.pop() {
        let window = windows.get(handle)?;
        if handle != session.root() && window.style & STYLE_VISIBLE == 0 {
            continue;
        }
        if window.thread == thread && is_wanted(handle, window) {
            return Some(handle);
        }
        waiting.extend(window.children.iter().rev());
    }
    None
}

pub(crate) fn has_unpainted(session: &Session, thread: u32) -> bool {
    let is_unpainted = |_, window: &Window| window.needs_frame || window.needs_paint();
    find_of_thread(session, thread, is_unpainted).is_some()
}

pub(crate) fn paint_frames(session: &Session, thread: u32) {
    let mut seen = Vec::new();
    while let Some(handle) = find_of_thread(session, thread, |handle, window| {
        window.needs_frame && !seen.contains(&handle)
    }) {
        seen.push(handle);
        let is_covered = is_below_unpainted(&session.windows.lock(), handle);
        if !is_covered {
            paint_frame(session, handle);
        }
    }
}

pub(crate) fn next_to_paint(
    session: &Session,
    thread: u32,
    accepts: impl Fn(u32) -> bool,
) -> Option<u32> {
    let mut unpainted = Vec::new();
    find_of_thread(session, thread, |handle, window| {
        if window.needs_paint() {
            unpainted.push(handle);
        }
        false
    });
    let found = unpainted.into_iter().find(|handle| accepts(*handle))?;
    let beneath = painted_before(&session.windows.lock(), found, accepts);
    Some(beneath.unwrap_or(found))
}

fn is_see_through(window: &Window) -> bool {
    window.extended_style & EXTENDED_TRANSPARENT != 0
}

fn painted_before(windows: &Windows, handle: u32, accepts: impl Fn(u32) -> bool) -> Option<u32> {
    let window = windows
        .get(handle)
        .filter(|window| is_see_through(window))?;
    let siblings = &windows.get(window.parent)?.children;
    let beneath = siblings.iter().skip_while(|other| **other != handle);
    beneath.copied().skip(1).find(|other| {
        windows.get(*other).is_some_and(|sibling| {
            !is_see_through(sibling)
                && sibling.thread == window.thread
                && sibling.style & STYLE_VISIBLE != 0
                && sibling.needs_paint()
        }) && accepts(*other)
    })
}

pub(crate) fn take_paint_message(session: &Session, handle: u32) {
    if let Some(window) = session.windows.lock().get_mut(handle) {
        window.needs_paint_message = false;
    }
}

fn paint_frame(session: &Session, handle: u32) {
    let window = {
        let mut windows = session.windows.lock();
        windows
            .get_mut(handle)
            .and_then(|window| std::mem::take(&mut window.needs_frame).then(|| window.clone()))
    };
    let Some(window) = window else {
        return;
    };
    if frame::is_composed(&window) {
        default::paint_margin(session, &window);
    }
    send(session, handle, WM_NCPAINT, 1, 0);
}

fn erase(session: &Session, handle: u32, dc: u32) -> bool {
    let needs_erase = session
        .windows
        .lock()
        .get_mut(handle)
        .is_some_and(|window| std::mem::take(&mut window.needs_erase));
    needs_erase && send(session, handle, WM_ERASEBKGND, dc.into(), 0) == 0
}

pub(crate) fn kept_context(session: &Session, handle: u32, area: Area) -> Option<u32> {
    const OWN_CONTEXT: u32 = 0x0020;
    const CONTEXT_OF_CLASS: u32 = 0x0040;
    let (class, is_own, kept) = {
        let windows = session.windows.lock();
        let window = windows.get(handle)?;
        let class = windows.classes.get(window.class)?;
        let is_own = class.style & OWN_CONTEXT != 0;
        if !is_own && class.style & CONTEXT_OF_CLASS == 0 {
            return None;
        }
        let kept = if is_own { window.own_dc } else { class.context };
        (window.class, is_own, kept)
    };
    let target = Target::Window { handle, area };
    if kept != 0 {
        session.gdi.aim(kept, target);
        return Some(kept);
    }
    let made = session.gdi.create_dc(target, None).ok()?;
    let mut windows = session.windows.lock();
    if !is_own {
        windows.classes.get_mut(class)?.context = made;
    } else {
        windows.get_mut(handle)?.own_dc = made;
    }
    Some(made)
}

pub(crate) fn begin(session: &Session, handle: u32) -> Option<Paint> {
    paint_frame(session, handle);
    let (update, client, style) = {
        let mut windows = session.windows.lock();
        let window = windows.get_mut(handle)?;
        window.needs_paint_message = false;
        let update = std::mem::take(&mut window.update);
        let found = (update, window.client, window.style);
        windows.publish(&session.desktop, handle);
        found
    };
    let area = if style & STYLE_CLIP_CHILDREN != 0 {
        Area::ClientWithoutChildren
    } else {
        Area::Client
    };
    let bounds = update.bounds();
    let dc = match kept_context(session, handle, area) {
        Some(dc) => {
            session.gdi.limit(dc, Some(update));
            dc
        }
        None => {
            let target = Target::Window { handle, area };
            session.gdi.create_dc(target, Some(update)).ok()?
        }
    };
    let still_needs = erase(session, handle, dc);
    Some(Paint {
        dc: dc.into(),
        needs_erase: still_needs.into(),
        area: bounds
            .intersection(&client)
            .offset(client.origin().negated()),
        ..Paint::default()
    })
}

pub(crate) fn end(session: &Session, dc: u32) {
    if session.is_own_dc(dc) {
        session.gdi.limit(dc, None);
    } else {
        session.gdi.remove(dc);
    }
}

fn is_below_unpainted(windows: &Windows, handle: u32) -> bool {
    let mut at = handle;
    while let Some(window) = windows.get(at)
        && window.style & STYLE_CHILD != 0
        && let Some(around) = windows.get(window.parent)
        && around.style & STYLE_CLIP_CHILDREN == 0
        && around.thread == window.thread
    {
        if !around.update.is_empty() {
            return true;
        }
        at = window.parent;
    }
    false
}

pub(crate) fn update_now(session: &Session, handle: u32) {
    let can_paint = {
        let windows = session.windows.lock();
        windows.is_visible(handle) && !is_below_unpainted(&windows, handle)
    };
    if can_paint {
        paint_frame(session, handle);
    }
    let (needs_paint, children) = {
        let windows = session.windows.lock();
        let Some(window) = windows.get(handle) else {
            return;
        };
        let mut children = window.children.clone();
        children.sort_by_key(|child| windows.get(*child).is_some_and(is_see_through));
        (can_paint && window.needs_paint(), children)
    };
    if needs_paint {
        take_paint_message(session, handle);
        send(session, handle, WM_PAINT, 0, 0);
    }
    for child in children {
        update_now(session, child);
    }
}

fn erase_now(session: &Session, handle: u32) {
    paint_frame(session, handle);
    let update = session
        .windows
        .lock()
        .get(handle)
        .map(|window| window.update.clone());
    let target = Target::Window {
        handle,
        area: Area::Client,
    };
    if let Ok(dc) = session.gdi.create_dc(target, update) {
        if erase(session, handle, dc)
            && let Some(window) = session.windows.lock().get_mut(handle)
        {
            window.needs_erase = true;
        }
        session.gdi.remove(dc);
    }
}

pub(crate) fn redraw(session: &Session, handle: u32, region: Option<Region>, flags: u32) -> bool {
    let (whole, client, style) = {
        let windows = session.windows.lock();
        let Some(window) = windows.get(handle) else {
            return false;
        };
        (window.rect, window.client, window.style)
    };
    let with_children = flags & REDRAW_NO_CHILDREN == 0
        && (flags & REDRAW_ALL_CHILDREN != 0 || style & STYLE_CLIP_CHILDREN == 0);
    if flags & REDRAW_INVALIDATE != 0 {
        let all = if flags & REDRAW_FRAME != 0 {
            whole
        } else {
            client
        };
        let region = region.unwrap_or_else(|| all.into());
        let erases = flags & REDRAW_ERASE != 0;
        invalidate(session, handle, region, erases, with_children);
    } else if flags & REDRAW_VALIDATE != 0 {
        validate(session, handle, region.as_ref());
        if flags & REDRAW_NO_ERASE != 0
            && let Some(window) = session.windows.lock().get_mut(handle)
        {
            window.needs_erase = false;
        }
    }
    if flags & REDRAW_INTERNAL != 0
        && let Some(window) = session.windows.lock().get_mut(handle)
    {
        window.needs_paint_message = true;
    }
    if flags & REDRAW_NOW != 0 {
        update_now(session, handle);
    } else if flags & REDRAW_ERASE_NOW != 0 {
        erase_now(session, handle);
    }
    true
}
