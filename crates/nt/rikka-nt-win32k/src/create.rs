use rikka_encoding::to_utf16_bytes;
use rikka_nt_abi::{NtStatus, Plain};
use rikka_nt_kernel::subsystem::{call_user, current_thread_id, process_id};

use crate::app_frame::{self, AppFrame};
use crate::classes::ClassId;
use crate::events::{self, event, object};
use crate::frame;
use crate::geometry::{Point, Rect};
use crate::hooks::{self, Creation};
use crate::messages::{
    Parcel, WM_CREATE, WM_DESTROY, WM_GETMINMAXINFO, WM_NCCREATE, WM_NCDESTROY, WM_PARENTNOTIFY,
    call_window, send, send_parcel, send_structure,
};
use crate::position::{self, SHOW_HIDE, SHOW_MAXIMIZED, SHOW_MINIMIZED, SHOW_SHOW};
use crate::session::Session;
use crate::standing::WantedStanding;
use crate::tasks::Task;
use crate::windows::{
    EXTENDED_DIALOG_FRAME, EXTENDED_WINDOW_EDGE, NewWindow, STYLE_CAPTION, STYLE_CHILD,
    STYLE_CLIP_SIBLINGS, STYLE_DIALOG_FRAME, STYLE_MAXIMIZED, STYLE_MINIMIZED, STYLE_POPUP,
    STYLE_THICK_FRAME, STYLE_VISIBLE,
};

const USE_DEFAULT: i32 = i32::MIN;
pub(crate) const MESSAGE_PARENT: u64 = u64::MAX - 2;
const CASCADE_STEP: i32 = 26;
const CASCADE_STEPS: i32 = 10;
const CREATE_FAILED: u64 = u64::MAX;
const NO_PARENT_NOTIFY: u32 = 0x4;

const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;
const ERROR_CREATE_CHILD_WITHOUT_PARENT: u32 = 1406;

#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub(crate) standing: WantedStanding,
    pub(crate) app_frame: Option<AppFrame>,
    pub(crate) class: ClassId,
    pub(crate) class_name: String,
    pub(crate) title: Option<String>,
    pub(crate) style: u32,
    pub(crate) extended_style: u32,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) parent: u64,
    pub(crate) menu: u64,
    pub(crate) instance: u64,
    pub(crate) parameter: u64,
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
struct CreateArguments {
    parameter: u64,
    instance: u64,
    menu: u64,
    parent: u64,
    height: i32,
    width: i32,
    y: i32,
    x: i32,
    style: u32,
    padding: u32,
    title: u64,
    class: u64,
    extended_style: u32,
    end: u32,
}

unsafe impl Plain for CreateArguments {}

pub(crate) type Limits = [i32; 10];

fn with_implied_styles(style: u32, extended: u32) -> (u32, u32) {
    let mut style = style;
    let mut extended = extended;
    if style & STYLE_CHILD == 0 {
        style |= STYLE_CLIP_SIBLINGS;
        if style & STYLE_POPUP == 0 {
            style |= STYLE_CAPTION;
        }
    }
    let has_frame = style & (STYLE_THICK_FRAME | STYLE_DIALOG_FRAME) != 0;
    let is_plain = style & (STYLE_CHILD | STYLE_POPUP) != 0;
    if extended & EXTENDED_DIALOG_FRAME != 0 || has_frame && !is_plain || has_frame {
        extended |= EXTENDED_WINDOW_EDGE;
    } else {
        extended &= !EXTENDED_WINDOW_EDGE;
    }
    (style, extended)
}

fn default_place(session: &Session, request: &Request) -> Rect {
    let screen = session.screen();
    let step = session.windows.lock().top_levels().len() as i32 % CASCADE_STEPS;
    let corner = (step + 1) * CASCADE_STEP;
    let (x, y) = if request.x == USE_DEFAULT {
        (corner, corner)
    } else {
        (request.x, request.y)
    };
    let (width, height) = if request.width == USE_DEFAULT {
        (screen.width() * 3 / 4, screen.height() * 3 / 4)
    } else {
        (request.width, request.height)
    };
    Rect::of_window(x, y, width, height)
}

pub(crate) fn size_limits(session: &Session, handle: u32) -> Limits {
    const LEAST_WIDTH: i32 = 136;
    const LEAST_HEIGHT: i32 = 39;
    let screen = session.screen();
    let dots = session.dots();
    let (style, extended, room) = {
        let windows = session.windows.lock();
        let window = windows.get(handle);
        let parent = window
            .filter(|window| window.style & STYLE_CHILD != 0)
            .and_then(|window| windows.get(window.parent));
        let room = parent.map_or(screen, |parent| parent.client);
        window.map_or((0, 0, room), |window| {
            (window.style, window.extended_style, room)
        })
    };
    let border = frame::border(style, extended, dots);
    let (width, height) = (room.width() + 2 * border, room.height() + 2 * border);
    let least = if style & STYLE_CAPTION == STYLE_CAPTION {
        (dots.scale(LEAST_WIDTH), dots.scale(LEAST_HEIGHT))
    } else {
        (2 * border, 2 * border)
    };
    let limits = [
        0,
        0,
        width,
        height,
        -border,
        -border,
        least.0,
        least.1,
        screen.width() + 20,
        screen.height() + 20,
    ];
    send_structure(session, handle, WM_GETMINMAXINFO, 0, limits).1
}

fn owner_and_parent(session: &Session, request: &Request) -> Result<(u32, u32), u32> {
    let root = session.root();
    if request.parent == MESSAGE_PARENT {
        return Ok((0, session.message_root()));
    }
    let given = request.parent as u32;
    let is_child = request.style & (STYLE_CHILD | STYLE_POPUP) == STYLE_CHILD;
    if given == 0 && is_child {
        return Err(ERROR_CREATE_CHILD_WITHOUT_PARENT);
    }
    if given == 0 || given == root {
        return Ok((0, root));
    }
    let windows = session.windows.lock();
    if windows.get(given).is_none() {
        return Err(ERROR_INVALID_WINDOW_HANDLE);
    }
    if is_child {
        return Ok((0, given));
    }
    Ok((windows.top_level(given), root))
}

fn send_creation(
    session: &Session,
    handle: u32,
    number: u32,
    request: &Request,
    arguments: CreateArguments,
) -> u64 {
    let mut parcel = Parcel::creation(
        number,
        &arguments,
        request.title.as_deref(),
        &request.class_name,
    );
    send_parcel(session, handle, &mut parcel)
}

fn class_menu(session: &Session, request: &Request) -> u64 {
    let Some((instance, name)) = session
        .windows
        .lock()
        .classes
        .get(request.class)
        .map(|class| (class.instance, class.menu.wide))
    else {
        return 0;
    };
    if name == 0 {
        0
    } else {
        load_menu(instance, name)
    }
}

pub(crate) fn load_menu(instance: u64, name: u64) -> u64 {
    const CLIENT_LOAD_MENU: u32 = 76;
    let arguments = [0, 0, 0, 0, 0, instance, 0, name]
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect::<Vec<_>>();
    call_user(CLIENT_LOAD_MENU, arguments.len(), |_| arguments)
        .ok()
        .and_then(|answer| answer.first_chunk().map(|bytes| u64::from_le_bytes(*bytes)))
        .unwrap_or_default()
}

fn allowed_by_hooks(
    session: &Session,
    handle: u32,
    request: &Request,
    arguments: CreateArguments,
) -> bool {
    let text = |text: &str| to_utf16_bytes(&format!("{text}\0"));
    let creation = Creation {
        arguments: crate::messages::bytes_of(&arguments),
        behind: 0,
        names: Some([
            text(request.title.as_deref().unwrap_or_default()),
            text(&request.class_name),
        ]),
    };
    hooks::allow_creation(session, handle, creation).is_some()
}

pub(crate) fn create(session: &Session, mut request: Request) -> Result<u32, u32> {
    let (owner, parent) = owner_and_parent(session, &request)?;
    let (style, extended) = with_implied_styles(request.style, request.extended_style);
    request.style = style;
    request.extended_style = extended;
    let is_child = style & (STYLE_CHILD | STYLE_POPUP) == STYLE_CHILD;
    if !is_child && request.menu == 0 {
        request.menu = class_menu(session, &request);
    }
    let parent_origin = || {
        let windows = session.windows.lock();
        windows
            .get(parent)
            .map_or(Point::default(), |parent| parent.client.origin())
    };
    let origin = parent_origin();
    let rect = if is_child {
        let or_zero = |value: i32| if value == USE_DEFAULT { 0 } else { value };
        Rect::of_window(
            or_zero(request.x),
            or_zero(request.y),
            or_zero(request.width),
            or_zero(request.height),
        )
        .offset(origin)
    } else {
        default_place(session, &request)
    };
    session.writers.prepare_context(session, &request);
    let relative = if is_child { parent } else { owner };
    let relative = session
        .windows
        .lock()
        .get(relative)
        .map(|window| window.standing);
    let new = NewWindow {
        standing: request.standing.beside(relative),
        app_frame: request.app_frame,
        thread: current_thread_id(),
        process: process_id(),
        class: request.class,
        style: style & !STYLE_VISIBLE,
        extended_style: extended,
        instance: request.instance,
        parent,
        owner,
        rect,
        identifier: request.menu,
        title: String::new(),
    };
    let handle = session
        .windows
        .lock()
        .insert(&session.shared, &session.desktop, new)
        .ok_or(NtStatus::NO_MEMORY.0)?;
    {
        let mut windows = session.windows.lock();
        let context = session.writers.default_context(current_thread_id());
        if let Some(window) = windows.get_mut(handle) {
            window.input_context = context.into();
        }
        windows.publish(&session.desktop, handle);
    }
    for relative in [parent, owner] {
        session.windows.lock().share_input(handle, relative);
    }
    tracing::debug!(
        handle = format_args!("{handle:#x}"),
        class = ?request.class,
        parent = format_args!("{parent:#x}"),
        style = format_args!("{style:#x}"),
        ?rect,
        "new window"
    );
    allocate_extra(session, handle);
    crate::scroll::prepare(session, handle);
    let mut rect = rect;
    if style & (STYLE_THICK_FRAME | STYLE_CAPTION) != 0 && !is_child {
        let limits = size_limits(session, handle);
        rect.right = rect.left + rect.width().clamp(limits[6], limits[8].max(limits[6]));
        rect.bottom = rect.top + rect.height().clamp(limits[7], limits[9].max(limits[7]));
        if let Some(window) = session.windows.lock().get_mut(handle) {
            window.rect = rect;
            window.normal = rect;
        }
    }
    let arguments = CreateArguments {
        parameter: request.parameter,
        instance: request.instance,
        menu: request.menu,
        parent: request.parent,
        height: rect.height(),
        width: rect.width(),
        y: if is_child { request.y } else { rect.top },
        x: if is_child { request.x } else { rect.left },
        style,
        extended_style: extended,
        ..CreateArguments::default()
    };
    if !allowed_by_hooks(session, handle, &request, arguments) {
        finish(session, handle);
        return Err(0);
    }
    if send_creation(session, handle, WM_NCCREATE, &request, arguments) == 0 {
        finish(session, handle);
        return Err(0);
    }
    session.writers.prepare(session, &request);
    let mut parcel = Parcel::frame(vec![rect], None);
    send_parcel(session, handle, &mut parcel);
    let client = parcel.into_client().unwrap_or(rect);
    let moved = parent_origin();
    {
        let mut windows = session.windows.lock();
        let is_below_same_parent = windows.get_mut(handle).is_some_and(|window| {
            window.client = client;
            is_child && window.parent == parent
        });
        if is_below_same_parent {
            let by = Point {
                x: moved.x - origin.x,
                y: moved.y - origin.y,
            };
            windows.translate(&session.desktop, handle, by);
        }
        windows.link(&session.desktop, handle);
    }
    tracing::debug!(handle, class = request.class_name, ?rect, ?client, "window");
    if send_creation(session, handle, WM_CREATE, &request, arguments) == CREATE_FAILED {
        destroy(session, handle);
        return Err(0);
    }
    if style & (STYLE_CHILD | STYLE_POPUP) == 0 {
        let mut windows = session.windows.lock();
        if let Some(window) = windows.get_mut(handle) {
            window.awaits_size = true;
        }
    } else {
        position::tell_size(session, handle);
    }
    position::arrange_as_created(session, handle);
    if is_child && parent != session.root() && extended & NO_PARENT_NOTIFY == 0 {
        let wide = u64::from(WM_CREATE) | (request.menu & 0xffff) << 16;
        send(session, parent, WM_PARENTNOTIFY, wide, handle.into());
    }
    events::raise(session, event::CREATED, handle, object::WINDOW);
    if style & STYLE_VISIBLE != 0 {
        let how = if style & STYLE_MAXIMIZED != 0 {
            SHOW_MAXIMIZED
        } else if style & STYLE_MINIMIZED != 0 {
            SHOW_MINIMIZED
        } else {
            SHOW_SHOW
        };
        position::show(session, handle, how);
    }
    if session.windows.lock().get(handle).is_none() {
        return Err(0);
    }
    Ok(handle)
}

const CLIENT_INFORMATION_LEN: u32 = 0x30;
const CLIENT_ALLOCATE_EXTRA: u32 = 123;
const CLIENT_FREE_EXTRA: u32 = 124;

fn allocate_extra(session: &Session, handle: u32) {
    let extra_len = session
        .windows
        .lock()
        .get(handle)
        .map_or(0, |window| window.extra_len);
    let len = extra_len.next_multiple_of(8) + CLIENT_INFORMATION_LEN;
    let answer = call_user(CLIENT_ALLOCATE_EXTRA, 4, |_| len.to_le_bytes().to_vec());
    let extra = answer
        .ok()
        .and_then(|answer| answer.first_chunk().map(|bytes| u64::from_le_bytes(*bytes)));
    let mut windows = session.windows.lock();
    if let Some(window) = windows.get_mut(handle) {
        window.extra = extra.unwrap_or_default();
    }
    windows.publish(&session.desktop, handle);
}

fn free_extra(session: &Session, handle: u32) {
    let Some((at, extra)) = session
        .windows
        .lock()
        .get(handle)
        .map(|window| (window.at as u64, window.extra))
    else {
        return;
    };
    if extra != 0 {
        let arguments = [session.desktop.address() + at, extra];
        let bytes = arguments.iter().flat_map(|word| word.to_le_bytes());
        let bytes: Vec<u8> = bytes.collect();
        if let Err(status) = call_user(CLIENT_FREE_EXTRA, bytes.len(), |_| bytes) {
            tracing::debug!(%status, "failed to free extra bytes of window");
        }
    }
}

fn destroy_tree(session: &Session, handle: u32) {
    events::raise(session, event::DESTROYED, handle, object::WINDOW);
    call_window(session, handle, WM_DESTROY, 0, 0);
    let children = session
        .windows
        .lock()
        .get(handle)
        .map(|window| window.children.clone())
        .unwrap_or_default();
    for child in children {
        destroy_tree(session, child);
    }
}

fn finish(session: &Session, handle: u32) {
    let children = session
        .windows
        .lock()
        .get(handle)
        .map(|window| window.children.clone())
        .unwrap_or_default();
    for child in children {
        finish(session, child);
    }
    call_window(session, handle, WM_NCDESTROY, 0, 0);
    if let Some(thread) = session.threads.get(current_thread_id()) {
        thread.queue.forget_window(handle);
        thread
            .tracked
            .lock()
            .retain(|tracking| tracking.window != handle);
    }
    free_extra(session, handle);
    session.writers.window_gone(session, handle);
    session.clipboard.window_gone(session, handle);
    session.display.forget(handle);
    session.remove_window(handle);
}

fn part_with_others(session: &Session, handle: u32) {
    let own = current_thread_id();
    let guest = app_frame::guest_of(session, handle);
    let mut waiting = vec![handle];
    let mut others = Vec::new();
    {
        let mut windows = session.windows.lock();
        while let Some(parent) = waiting.pop() {
            let children = windows
                .get(parent)
                .map(|window| window.children.clone())
                .unwrap_or_default();
            for child in children {
                let thread = windows.get(child).map_or(own, |window| window.thread);
                if thread == own {
                    waiting.push(child);
                } else {
                    others.push((child, thread));
                }
            }
        }
        for (child, _) in &others {
            windows.reparent(&session.desktop, *child, session.message_root());
        }
    }
    if let Some(guest) = guest {
        app_frame::set_childhood(session, guest, false);
    }
    for (child, thread) in others {
        if Some(child) == guest {
            continue;
        }
        if let Some(thread) = session.threads.get(thread) {
            thread.queue.post_task(Task::Destroy(child));
        }
    }
}

pub(crate) fn destroy(session: &Session, handle: u32) -> bool {
    let Some(window) = session.windows.lock().get(handle).cloned() else {
        return false;
    };
    if window.thread != current_thread_id()
        || window.is_destroyed
        || !hooks::allows(session, hooks::TRAINING_DESTROY, handle.into(), 0)
    {
        return false;
    }
    let owned: Vec<u32> = {
        let mut windows = session.windows.lock();
        if let Some(window) = windows.get_mut(handle) {
            window.is_destroyed = true;
        }
        windows
            .iter()
            .filter(|other| other.owner == handle)
            .map(|other| other.handle)
            .collect()
    };
    let is_child = window.style & STYLE_CHILD != 0;
    if is_child && window.extended_style & NO_PARENT_NOTIFY == 0 {
        let wide = u64::from(WM_DESTROY) | (window.identifier & 0xffff) << 16;
        send(session, window.parent, WM_PARENTNOTIFY, wide, handle.into());
    }
    position::show(session, handle, SHOW_HIDE);
    for other in owned {
        let thread = session
            .windows
            .lock()
            .get(other)
            .map_or(0, |window| window.thread);
        if thread == current_thread_id() {
            destroy(session, other);
        } else if let Some(thread) = session.threads.get(thread) {
            thread.queue.post_task(Task::Destroy(other));
        }
    }
    part_with_others(session, handle);
    destroy_tree(session, handle);
    finish(session, handle);
    if is_child {
        position::update_parts(session, window.parent);
    }
    true
}

const _: () = assert!(size_of::<CreateArguments>() == 0x50);
