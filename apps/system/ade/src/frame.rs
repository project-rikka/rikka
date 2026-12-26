use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};
use rikka_types::{Key, Modifiers};
use rikka_widgets::row;

use crate::labels;
use crate::project;
use crate::roster::Roster;
use crate::screen::{Page, Screen};
use crate::settings::{self, Section};
use crate::trust;
use crate::welcome;
use crate::workbench::{FrameId, Projects, Workbench};

const WIDTH: f32 = 1180.0;
const HEIGHT: f32 = 780.0;
const LEAST_WIDTH: f32 = 880.0;
const LEAST_HEIGHT: f32 = 560.0;
const NEW_WINDOW: &str = "--new-window";

pub(crate) enum Arrival {
    Launch(LaunchRequest),
    Show(PathBuf),
    Empty,
}

#[derive(Clone, Default)]
pub(crate) struct Doors(Rc<RefCell<Entry>>);

#[derive(Default)]
struct Entry {
    sender: Option<Sender<Shared<Workbench>>>,
    waiting: Vec<LaunchRequest>,
    opening: bool,
}

impl Doors {
    pub(crate) fn arrive(&self, workbench: &Shared<Workbench>, request: LaunchRequest) {
        let mut entry = self.0.borrow_mut();
        if let Some(sender) = &entry.sender {
            let sent = sender.send(move |shared: &mut Shared<Workbench>| launched(shared, request));
            if sent.is_err() {
                tracing::warn!("failed to hand a launch to the open ADE window");
            }
            return;
        }
        if entry.opening {
            entry.waiting.push(request);
            return;
        }
        entry.opening = true;
        let token = request.token().map(str::to_owned);
        open_window(window(
            workbench.handle(),
            self.clone(),
            FrameId::FIRST,
            Arrival::Launch(request),
            token,
        ));
    }

    fn opened(&self, sender: &Sender<Shared<Workbench>>) -> Vec<LaunchRequest> {
        let mut entry = self.0.borrow_mut();
        if entry.sender.is_none() {
            entry.sender = Some(sender.clone());
        }
        std::mem::take(&mut entry.waiting)
    }
}

impl std::fmt::Debug for Doors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Doors").finish_non_exhaustive()
    }
}

pub(crate) fn window(
    shared: Shared<Workbench>,
    doors: Doors,
    frame: FrameId,
    arrival: Arrival,
    token: Option<String>,
) -> Window<Shared<Workbench>> {
    let made: Rc<Cell<Option<Sender<Shared<Workbench>>>>> = Rc::default();
    let making = Rc::clone(&made);
    let arrival = Cell::new(Some(arrival));
    Window::new(
        move |sender: Sender<Shared<Workbench>>| {
            making.set(Some(sender));
            shared
        },
        move |shared: &Shared<Workbench>| view(shared.get(), frame),
    )
    .title_from(move |shared: &Shared<Workbench>| title(shared.get(), frame))
    .size(WIDTH, HEIGHT)
    .min_size(LEAST_WIDTH, LEAST_HEIGHT)
    .activation_token(token)
    .on_start(move |shared: &mut Shared<Workbench>| {
        let (Some(sender), Some(arrival)) = (made.take(), arrival.take()) else {
            return;
        };
        started(shared, &doors, frame, sender, arrival);
    })
    .on_focus(move |roster: &mut Roster| roster.focus(frame))
    .on_close_request(move |workbench: &mut Workbench| {
        workbench.hide(frame);
        request_window(WindowRequest::Hide);
    })
    .on_chord(
        Key::Char('n'),
        Modifiers::CONTROL | Modifiers::SHIFT,
        move |shared: &mut Shared<Workbench>| open_empty(shared),
    )
    .caption(move |shared: &Shared<Workbench>| bar(shared.get(), frame))
}

fn started(
    shared: &mut Shared<Workbench>,
    doors: &Doors,
    frame: FrameId,
    sender: Sender<Shared<Workbench>>,
    arrival: Arrival,
) {
    let waiting = doors.opened(&sender);
    let workbench = shared.get_mut();
    let first = workbench.roster().is_empty();
    workbench.roster_mut().attach(frame, sender.clone());
    if first {
        workbench.roster_mut().start_vigil(sender);
        workbench.glance_shelf();
        if let Some(changes) = workbench.setup().llm.changes() {
            stream(changes, |workbench: &mut Workbench, announced| {
                workbench.accounts_changed(announced);
            });
        }
    }
    let mut more = Vec::new();
    match arrival {
        Arrival::Launch(request) => {
            let mut roots = roots_of(&request).into_iter();
            let last = workbench
                .setup()
                .config
                .last()
                .map(PathBuf::from)
                .filter(|_| !request.has_flag(NEW_WINDOW));
            if let Some(root) = roots.next().or(last) {
                workbench.show(frame, root);
            }
            more.extend(roots);
        }
        Arrival::Show(root) => {
            workbench.show(frame, root);
        }
        Arrival::Empty => {}
    }
    for root in more {
        open_frame(shared, Some(root), Summons::Token(None));
    }
    for request in waiting {
        launched(shared, request);
    }
}

fn launched(shared: &mut Shared<Workbench>, request: LaunchRequest) {
    let token = request.token().map(str::to_owned);
    let mut roots = roots_of(&request).into_iter();
    match (roots.next(), request.has_flag(NEW_WINDOW)) {
        (first, true) => open_frame(shared, first, Summons::Token(token)),
        (first, false) => summon(shared, first, token),
    }
    for root in roots {
        open_frame(shared, Some(root), Summons::Token(None));
    }
}

fn roots_of(request: &LaunchRequest) -> Vec<PathBuf> {
    request
        .paths()
        .into_iter()
        .filter_map(project_root)
        .collect()
}

fn summon(shared: &mut Shared<Workbench>, root: Option<PathBuf>, token: Option<String>) {
    let workbench = shared.get_mut();
    let shown = root
        .as_deref()
        .and_then(|root| workbench.live(root))
        .and_then(|id| workbench.roster().shown_in(id));
    let roster = workbench.roster();
    let target = shown
        .or_else(|| roster.latest_visible())
        .or_else(|| roster.hidden_frame());
    let Some(frame) = target else {
        open_frame(shared, root, Summons::Token(token));
        return;
    };
    let hidden = roster.is_hidden(frame);
    let fallback = workbench.setup().config.last().map(PathBuf::from);
    match root.or_else(|| fallback.filter(|_| hidden)) {
        Some(root) if shown.is_none() => {
            workbench.show(frame, root);
        }
        _ => {}
    }
    workbench.roster_mut().activate(frame, token);
}

pub(crate) fn detach(shared: &mut Shared<Workbench>, from: FrameId, root: PathBuf) {
    let workbench = shared.get_mut();
    if let Some(id) = workbench.live(&root) {
        match workbench.roster().shown_in(id) {
            Some(frame) if frame == from => {
                workbench.roster_mut().show(from, None);
            }
            Some(frame) => {
                workbench.roster_mut().raise(frame);
                return;
            }
            None => {}
        }
    }
    open_frame(shared, Some(root), Summons::Raise);
}

fn open_empty(shared: &mut Shared<Workbench>) {
    open_frame(shared, None, Summons::Raise);
}

enum Summons {
    Raise,
    Token(Option<String>),
}

fn open_frame(shared: &mut Shared<Workbench>, root: Option<PathBuf>, summons: Summons) {
    let handle = shared.handle();
    let workbench = shared.get_mut();
    if let Some(frame) = workbench.roster().hidden_frame() {
        match root {
            Some(root) => {
                workbench.show(frame, root);
            }
            None => {
                workbench.roster_mut().show(frame, None);
            }
        }
        match summons {
            Summons::Raise => workbench.roster_mut().raise(frame),
            Summons::Token(token) => workbench.roster_mut().activate(frame, token),
        }
        return;
    }
    let frame = workbench.next_frame();
    let doors = workbench.doors().clone();
    let arrival = root.map_or(Arrival::Empty, Arrival::Show);
    let token = match summons {
        Summons::Raise => None,
        Summons::Token(token) => token,
    };
    open_window(window(handle, doors, frame, arrival, token));
}

fn project_root(path: PathBuf) -> Option<PathBuf> {
    let folder = match path.is_dir() {
        true => path,
        false => path.parent()?.to_owned(),
    };
    folder.canonicalize().ok().filter(|folder| folder.is_dir())
}

pub(crate) fn choose_folder(frame: FrameId) {
    let title = tr!("ade.welcome.chooser").to_string();
    let accept = tr!("ade.welcome.accept").to_string();
    let parent = window_identifier();
    spawn_blocking(
        move || chosen(&title, &accept, parent),
        move |workbench: &mut Workbench, picked: Option<PathBuf>| match picked {
            Some(root) => {
                workbench.show(frame, root);
            }
            None => skip_view(),
        },
    );
}

fn chosen(title: &str, accept: &str, parent: Option<WindowIdentifier>) -> Option<PathBuf> {
    match Chooser::open(title)
        .parent(parent)
        .accept_label(accept)
        .directory(true)
        .run()
    {
        Ok(ChooserResponse::Files(picked)) => picked.into_iter().next(),
        Ok(ChooserResponse::Cancelled) => None,
        Err(error) => {
            tracing::warn!(%error, "failed to open folder picker");
            None
        }
    }
}

fn title(workbench: &Workbench, frame: FrameId) -> Label {
    let shown = workbench
        .roster()
        .frame(frame)
        .and_then(|shown| shown.shown())
        .and_then(|id| workbench.project(id));
    match shown {
        Some(project) => tr!(
            "ade.window-title",
            project = &labels::file_name(project.root())
        ),
        None => tr!("ade.title"),
    }
}

fn view(workbench: &Workbench, frame: FrameId) -> Element {
    let Some(shown) = workbench.roster().frame(frame) else {
        return Element::empty();
    };
    let project = shown.shown().filter(|id| workbench.project(*id).is_some());
    let (page, content) = match (shown.screen(), workbench.untrusted(frame), project) {
        (Screen::Settings, _, _) => (Page::Settings, settings::view(workbench.settings()).any()),
        (Screen::Work, Some(root), _) => (
            Page::Trust,
            motion::swap(("ade-trust", root), trust::view(root, frame)),
        ),
        (Screen::Work, None, Some(id)) => (
            Page::Project,
            motion::swap(
                ("ade-project", id),
                scope_keyed(id, Projects::project_of, project::view(frame)),
            ),
        ),
        (Screen::Work, None, None) => (Page::Welcome, welcome::view(workbench, frame).any()),
    };
    page_stack(page.at(), content).fill().any()
}

fn bar(workbench: &Workbench, frame: FrameId) -> Option<CaptionBar> {
    let shown = workbench.roster().frame(frame)?;
    let project = shown
        .shown()
        .filter(|id| workbench.untrusted(frame).is_none() && workbench.project(*id).is_some());
    let bar = match (shown.screen(), project) {
        (Screen::Settings, _) => caption()
            .leading(
                button(
                    row! {
                        icon(MaterialSymbol::ARROW_BACK).extent(Length::px(16.0));
                        text(tr!("ade.settings.back")).label();
                    }
                    .gap(Space::TIGHT)
                    .align_items(Align::Center),
                )
                .ghost()
                .small()
                .on_press(move |workbench: &mut Workbench| workbench.leave_settings(frame)),
            )
            .center(text(tr!("ade.settings.title")).label().medium().no_wrap()),
        (Screen::Work, Some(id)) => {
            let root = workbench
                .project(id)
                .map(|project| project.root().to_owned());
            caption()
                .leading(scope_keyed(
                    id,
                    Projects::project_of,
                    row! {
                        project::sidebar_toggle(workbench);
                        icon(MaterialSymbol::FOLDER_OPEN).extent(Length::px(16.0));
                        text(root.as_deref().map(labels::file_name).unwrap_or_default())
                            .label()
                            .medium()
                            .no_wrap();
                        project::place();
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center),
                ))
                .center(scope_keyed(id, Projects::project_of, project::heading()))
                .trailing(
                    row! {
                        project::tool_details_toggle(workbench);
                        settings_button(frame);
                    }
                    .gap(Space::TIGHT)
                    .align_items(Align::Center),
                )
        }
        (Screen::Work, None) => caption()
            .leading(
                row! {
                    icon(MaterialSymbol::AUTO_AWESOME).extent(Length::px(16.0));
                    text(tr!("ade.title")).label().medium().no_wrap();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .trailing(settings_button(frame)),
    };
    Some(bar.into())
}

fn settings_button(frame: FrameId) -> impl View {
    button(icon(MaterialSymbol::SETTINGS).extent(Length::px(17.0)))
        .icon_only()
        .ghost()
        .small()
        .on_press(move |workbench: &mut Workbench| {
            workbench.open_settings(frame, Section::default());
        })
        .tooltip(tr!("ade.settings.title"))
}

pub(crate) fn sign_in(frame: FrameId) -> impl Fn(&mut Workbench) + 'static {
    move |workbench: &mut Workbench| workbench.open_settings(frame, Section::Llm)
}
