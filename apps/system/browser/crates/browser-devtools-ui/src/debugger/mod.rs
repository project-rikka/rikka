mod view;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use browser_devtools::{
    ActorEvent, ActorId, BreakpointList, BreakpointLocation, BreakpointOptions, EvaluationResult,
    EventBreakpointGroup, FrameForm, Grip, PauseState, ResourceChange, ResourceKind, Scope,
    SourceForm, SourceText, Step, TargetForm, Thread, ThreadConfiguration,
};
use rikka_app::prelude::*;
use rikka_ui::search::Search;

use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::object::{NodeId, ObjectTree};
use crate::widgets::reps::{self, Mode, Rep};

pub(crate) use view::view;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BreakpointKind {
    Plain,
    Conditional,
    Log,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Breakpoint {
    pub(crate) location: BreakpointLocation,
    pub(crate) options: BreakpointOptions,
    pub(crate) enabled: bool,
    pub(crate) label: String,
}

impl Breakpoint {
    pub(crate) fn kind(&self) -> BreakpointKind {
        match (&self.options.condition, &self.options.log_value) {
            (_, Some(_)) => BreakpointKind::Log,
            (Some(_), None) => BreakpointKind::Conditional,
            (None, None) => BreakpointKind::Plain,
        }
    }

    fn in_source(&self, source: &SourceForm) -> bool {
        match (&self.location.url, &source.url) {
            (Some(url), Some(source_url)) => url == source_url,
            _ => self.location.source.as_ref() == Some(&source.actor),
        }
    }

    fn matches(&self, source: &SourceForm, line: u32) -> bool {
        self.location.line == line && self.in_source(source)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Paused {
    pub(crate) thread: ActorId,
    pub(crate) why: String,
    pub(crate) exception: Option<Grip>,
    pub(crate) frames: Vec<FrameForm>,
    pub(crate) selected: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Watch {
    pub(crate) id: u64,
    pub(crate) expression: String,
    pub(crate) value: Option<Rep>,
    pub(crate) failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Formatting {
    Original,
    Pretty { indent: u32 },
}

impl Formatting {
    pub(crate) fn is_pretty(self) -> bool {
        matches!(self, Formatting::Pretty { .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OpenSource {
    pub(crate) actor: ActorId,
    pub(crate) formatting: Formatting,
}

#[derive(Clone, Debug)]
pub(crate) struct BreakpointEdit {
    pub(crate) source: ActorId,
    pub(crate) line: u32,
    pub(crate) kind: BreakpointKind,
    pub(crate) document: TextDocument,
}

impl PartialEq for BreakpointEdit {
    fn eq(&self, other: &BreakpointEdit) -> bool {
        self.source == other.source
            && self.line == other.line
            && self.kind == other.kind
            && self.document.same(&other.document)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Worker {
    pub(crate) target: TargetForm,
    pub(crate) thread: Thread,
}

#[derive(State)]
pub(crate) struct DebuggerPanel {
    #[untracked]
    thread: Option<Thread>,
    #[untracked]
    breakpoint_list: Option<BreakpointList>,
    #[untracked]
    thread_configuration: Option<ThreadConfiguration>,
    #[untracked]
    documents: HashMap<(ActorId, Formatting), TextDocument>,
    #[untracked]
    pending_reveal: Option<(String, u32, u32)>,
    #[untracked]
    scopes: Option<ObjectTree>,
    #[untracked]
    pub(crate) search: Search,
    #[untracked]
    filter: TextDocument,
    #[untracked]
    watch_input: TextDocument,
    #[untracked]
    xhr_input: TextDocument,
    #[untracked]
    next_watch: u64,
    #[untracked]
    workers: Vec<Worker>,
    documents_revision: Revision,
    scopes_revision: Revision,
    sources: Tracked<Arc<Vec<SourceForm>>>,
    open: Tracked<Arc<Vec<OpenSource>>>,
    shown: Tracked<Option<OpenSource>>,
    #[untracked]
    caret: Option<(u32, u32)>,
    breakable: Tracked<Arc<HashMap<ActorId, HashSet<u32>>>>,
    breakpoints: Tracked<Arc<Vec<Breakpoint>>>,
    paused: Tracked<Option<Paused>>,
    watches: Tracked<Arc<Vec<Watch>>>,
    pause_exceptions: Tracked<bool>,
    pause_caught: Tracked<bool>,
    skip: Tracked<bool>,
    xhr: Tracked<Arc<Vec<String>>>,
    event_groups: Tracked<Arc<Vec<EventBreakpointGroup>>>,
    active_events: Tracked<Arc<HashSet<String>>>,
    edit: Tracked<Option<BreakpointEdit>>,
    expanded_folders: Tracked<Arc<HashSet<String>>>,
    collapsed_sections: Tracked<Arc<HashSet<&'static str>>>,
    ratios: Tracked<(f32, f32)>,
    worker_list: Tracked<Arc<Vec<(String, String)>>>,
    gutter_menu: Tracked<Option<(u32, Point)>>,
}

impl DebuggerPanel {
    pub(crate) fn new() -> DebuggerPanel {
        DebuggerPanel {
            thread: None,
            breakpoint_list: None,
            thread_configuration: None,
            documents: HashMap::new(),
            pending_reveal: None,
            scopes: None,
            search: Search::new(),
            filter: TextDocument::new(""),
            watch_input: TextDocument::new(""),
            xhr_input: TextDocument::new(""),
            next_watch: 1,
            workers: Vec::new(),
            documents_revision: Revision::new(),
            scopes_revision: Revision::new(),
            sources: Tracked::new(Arc::new(Vec::new())),
            open: Tracked::new(Arc::new(Vec::new())),
            shown: Tracked::new(None),
            caret: None,
            breakable: Tracked::new(Arc::new(HashMap::new())),
            breakpoints: Tracked::new(Arc::new(Vec::new())),
            paused: Tracked::new(None),
            watches: Tracked::new(Arc::new(Vec::new())),
            pause_exceptions: Tracked::new(false),
            pause_caught: Tracked::new(false),
            skip: Tracked::new(false),
            xhr: Tracked::new(Arc::new(Vec::new())),
            event_groups: Tracked::new(Arc::new(Vec::new())),
            active_events: Tracked::new(Arc::new(HashSet::new())),
            edit: Tracked::new(None),
            expanded_folders: Tracked::new(Arc::new(HashSet::new())),
            collapsed_sections: Tracked::new(Arc::new(HashSet::from(["xhr", "events"]))),
            ratios: Tracked::new((0.2, 0.72)),
            worker_list: Tracked::new(Arc::new(Vec::new())),
            gutter_menu: Tracked::new(None),
        }
    }

    pub(crate) fn attach(&mut self, live: &Live) {
        self.thread = live.thread();
        self.breakpoint_list = live.base.breakpoints.clone();
        self.thread_configuration = live.base.thread_configuration.clone();
        self.sources.set(Arc::new(Vec::new()));
        self.open.set(Arc::new(Vec::new()));
        self.shown.set(None);
        self.documents.clear();
        self.documents_revision.changed();
        self.breakable.set(Arc::new(HashMap::new()));
        self.paused.set(None);
        self.scopes = None;
        self.workers.clear();
        self.worker_list.set(Arc::new(Vec::new()));
        if self.event_groups.is_empty()
            && let Some(thread) = self.thread.clone()
        {
            live.run(
                thread.event_breakpoints(),
                |toolbox: &mut Toolbox, groups: Vec<EventBreakpointGroup>| {
                    toolbox.debugger.event_groups.set(Arc::new(groups));
                },
            );
        }
    }

    pub(crate) fn selected_frame_actor(&self) -> Option<ActorId> {
        let paused = self.paused.as_ref()?;
        paused
            .frames
            .get(paused.selected)
            .map(|frame| frame.actor.clone())
    }

    pub(crate) fn watches(&self) -> Vec<(u64, String)> {
        self.watches
            .iter()
            .map(|watch| (watch.id, watch.expression.clone()))
            .collect()
    }

    pub(crate) fn worker_available(&mut self, live: &Live, target: &TargetForm) {
        let Some(actor) = target.scoped("threadActor") else {
            return;
        };
        self.workers.push(Worker {
            target: target.clone(),
            thread: Thread::new(live.client(), actor),
        });
        self.publish_workers();
    }

    pub(crate) fn worker_destroyed(&mut self, actor: &str) {
        let before = self.workers.len();
        self.workers
            .retain(|worker| worker.target.actor.as_str() != actor);
        if before != self.workers.len() {
            self.publish_workers();
        }
    }

    fn publish_workers(&mut self) {
        let list = self
            .workers
            .iter()
            .map(|worker| {
                (
                    worker.target.actor.as_str().to_owned(),
                    worker.target.url.clone(),
                )
            })
            .collect();
        self.worker_list.set(Arc::new(list));
    }

    fn thread_for(&self, actor: &ActorId) -> Option<Thread> {
        if self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.actor() == actor)
        {
            return self.thread.clone();
        }
        self.workers
            .iter()
            .find(|worker| worker.thread.actor() == actor)
            .map(|worker| worker.thread.clone())
            .or_else(|| self.thread.clone())
    }

    pub(crate) fn resources(&mut self, live: &Live, change: &ResourceChange) {
        match change {
            ResourceChange::Available(ResourceKind::Source, sources) => {
                let mut all = Vec::clone(&self.sources);
                let mut known: HashSet<ActorId> =
                    all.iter().map(|source| source.actor.clone()).collect();
                all.extend(
                    sources
                        .iter()
                        .filter_map(SourceForm::from_resource)
                        .filter(|source| known.insert(source.actor.clone())),
                );
                all.sort_by_cached_key(source_label);
                self.sources.set(Arc::new(all));
                if let Some((url, line, column)) = self.pending_reveal.take() {
                    self.reveal_url(live, &url, line, column);
                }
            }
            ResourceChange::Available(ResourceKind::ThreadState, states) => {
                for state in states {
                    match PauseState::from_resource(state) {
                        Some(pause) => self.paused_at(
                            live,
                            pause,
                            live.thread().map(|thread| thread.actor().clone()),
                        ),
                        None => self.resumed(),
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn event(&mut self, live: &Live, event: &ActorEvent) -> bool {
        let worker = self
            .workers
            .iter()
            .any(|worker| *worker.thread.actor() == event.actor);
        if !worker {
            return false;
        }
        match event.kind.as_str() {
            "paused" => {
                let state = serde_json::json!({
                    "state": "paused",
                    "why": event.packet.get("why").cloned().unwrap_or_default(),
                    "frame": event.packet.get("frame").cloned().unwrap_or_default(),
                });
                if let Some(pause) = PauseState::from_resource(&state) {
                    self.paused_at(live, pause, Some(event.actor.clone()));
                }
                true
            }
            "resumed" => {
                self.resumed();
                true
            }
            "newSource" => {
                if let Some(source) = event
                    .packet
                    .get("source")
                    .and_then(SourceForm::from_resource)
                {
                    let mut all = Vec::clone(&self.sources);
                    all.push(source);
                    self.sources.set(Arc::new(all));
                }
                true
            }
            _ => false,
        }
    }

    fn paused_at(&mut self, live: &Live, pause: PauseState, thread: Option<ActorId>) {
        let Some(thread_actor) = thread else {
            return;
        };
        let exception = pause.exception();
        self.paused.set(Some(Paused {
            thread: thread_actor.clone(),
            why: pause.why.clone(),
            exception,
            frames: pause.frame.clone().into_iter().collect(),
            selected: 0,
        }));
        if let Some(frame) = &pause.frame {
            self.show_frame(live, frame);
        }
        let Some(thread) = self.thread_for(&thread_actor) else {
            return;
        };
        live.run(
            thread.frames(0, 100),
            |toolbox: &mut Toolbox, frames: Vec<FrameForm>| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                let debugger = &mut toolbox.debugger;
                let Some(mut paused) = (*debugger.paused).clone() else {
                    return;
                };
                if frames.is_empty() {
                    return;
                }
                paused.frames = frames;
                paused.selected = 0;
                debugger.paused.set(Some(paused));
                debugger.load_scopes(&live);
                toolbox.refresh_watches();
            },
        );
    }

    fn resumed(&mut self) {
        self.paused.set(None);
        self.scopes = None;
        self.scopes_revision.changed();
    }

    fn show_frame(&mut self, live: &Live, frame: &FrameForm) {
        if let Some(location) = &frame.location {
            self.reveal_actor(live, &location.actor, location.line, location.column);
        }
    }

    pub(crate) fn select_frame(&mut self, live: &Live, index: usize) {
        let Some(mut paused) = (*self.paused).clone() else {
            return;
        };
        let Some(frame) = paused.frames.get(index).cloned() else {
            return;
        };
        paused.selected = index;
        self.paused.set(Some(paused));
        self.show_frame(live, &frame);
        self.load_scopes(live);
    }

    fn load_scopes(&mut self, live: &Live) {
        let Some(paused) = (*self.paused).clone() else {
            return;
        };
        let Some(frame) = paused.frames.get(paused.selected).cloned() else {
            return;
        };
        let Some(thread) = self.thread_for(&paused.thread) else {
            return;
        };
        live.run(
            thread.scopes(&frame.actor),
            move |toolbox: &mut Toolbox, scopes: Vec<Scope>| {
                toolbox.debugger.set_scopes(&frame, scopes);
            },
        );
    }

    fn set_scopes(&mut self, frame: &FrameForm, scopes: Vec<Scope>) {
        let mut groups = Vec::new();
        for (at, scope) in scopes.into_iter().enumerate() {
            let mut members: Vec<(String, Grip)> = Vec::new();
            if at == 0 {
                if let Some(this) = &frame.this {
                    members.push(("<this>".to_owned(), this.clone()));
                }
                if let Some(paused) = self.paused.as_ref()
                    && let Some(exception) = &paused.exception
                {
                    members.push(("<exception>".to_owned(), exception.clone()));
                }
            }
            members.extend(
                scope
                    .arguments
                    .into_iter()
                    .map(|binding| (binding.name, binding.value)),
            );
            let mut variables: Vec<(String, Grip)> = scope
                .variables
                .into_iter()
                .map(|binding| (binding.name, binding.value))
                .collect();
            variables.sort_by(|a, b| a.0.cmp(&b.0));
            members.extend(variables);
            let label = match (scope.kind.as_str(), &scope.function_name, &scope.object) {
                ("function", Some(name), _) => name.clone(),
                ("function", None, _) => "<anonymous>".to_owned(),
                ("object" | "with", _, Some(object)) => {
                    let class = object
                        .object()
                        .map(|object| object.class.clone())
                        .unwrap_or_default();
                    if let Some(object) = object.object() {
                        members.push((String::new(), Grip::Object(object.clone())));
                    }
                    match scope.scope_kind.as_deref() {
                        Some("global") | None => {
                            format!("{class}: {}", tr!("devtools.debugger.global"))
                        }
                        Some(kind) => format!("{class}: {kind}"),
                    }
                }
                _ => tr!("devtools.debugger.block").to_string(),
            };
            groups.push((label, members, at == 0));
        }
        self.scopes = Some(ObjectTree::groups(groups));
        self.scopes_revision.changed();
    }

    pub(crate) fn scope_rows(&self) -> Vec<crate::widgets::object::Row> {
        self.scopes_revision.read();
        self.scopes
            .as_ref()
            .map(ObjectTree::rows)
            .unwrap_or_default()
    }

    pub(crate) fn toggle_scope(&mut self, live: &Live, node: NodeId) {
        let Some(tree) = self.scopes.as_mut() else {
            return;
        };
        let loading = tree.toggle(node, live.client());
        self.scopes_revision.changed();
        if let Some((node, future)) = loading {
            live.settle(future, move |toolbox: &mut Toolbox, children| {
                if let Some(tree) = toolbox.debugger.scopes.as_mut() {
                    tree.settle(node, children);
                    toolbox.debugger.scopes_revision.changed();
                }
            });
        }
    }

    pub(crate) fn resume(&mut self, live: &Live) {
        let Some(paused) = (*self.paused).clone() else {
            if let Some(thread) = &self.thread {
                thread.interrupt();
            }
            return;
        };
        if let Some(thread) = self.thread_for(&paused.thread) {
            live.run(thread.resume(), |_, ()| {});
        }
    }

    pub(crate) fn step(&mut self, live: &Live, step: Step) {
        let Some(paused) = (*self.paused).clone() else {
            return;
        };
        let frame = paused
            .frames
            .get(paused.selected)
            .map(|frame| frame.actor.clone());
        if let Some(thread) = self.thread_for(&paused.thread) {
            live.run(thread.step(step, frame.as_ref()), |_, ()| {});
        }
    }

    pub(crate) fn source(&self, actor: &ActorId) -> Option<&SourceForm> {
        self.sources.iter().find(|source| source.actor == *actor)
    }

    pub(crate) fn document(&self, open: &OpenSource) -> Option<&TextDocument> {
        self.documents_revision.read();
        self.documents.get(&(open.actor.clone(), open.formatting))
    }

    pub(crate) fn open_source(&mut self, live: &Live, actor: &ActorId, formatting: Formatting) {
        let open = OpenSource {
            actor: actor.clone(),
            formatting,
        };
        if !self.open.contains(&open) {
            Arc::make_mut(&mut self.open).push(open.clone());
        }
        self.shown.set(Some(open.clone()));
        self.load_breakable(live, actor);
        if self.documents.contains_key(&(actor.clone(), formatting)) {
            return;
        }
        let Some(thread) = self.thread.clone() else {
            return;
        };
        let source = thread.source(actor);
        let url = self
            .source(actor)
            .and_then(|source| source.url.clone())
            .unwrap_or_default();
        let tools = live.tools();
        let actor = actor.clone();
        live.run(
            async move {
                let text = source.text().await?;
                match (formatting, tools) {
                    (Formatting::Pretty { indent }, Some(tools)) => {
                        let pretty = tools.pretty_print(&url, &text.text, indent).await?;
                        Ok(SourceText {
                            text: pretty.code,
                            content_type: text.content_type,
                        })
                    }
                    _ => Ok(text),
                }
            },
            move |toolbox: &mut Toolbox, text: SourceText| {
                let debugger = &mut toolbox.debugger;
                debugger
                    .documents
                    .insert((actor.clone(), formatting), TextDocument::new(&text.text));
                debugger.documents_revision.changed();
                if let Some((line, column)) = debugger.caret {
                    debugger.place_caret(line, column);
                }
            },
        );
    }

    fn load_breakable(&mut self, live: &Live, actor: &ActorId) {
        if self.breakable.contains_key(actor) {
            return;
        }
        let Some(thread) = self.thread.clone() else {
            return;
        };
        let actor = actor.clone();
        live.run(
            thread.source(&actor).breakable_lines(),
            move |toolbox: &mut Toolbox, lines: Vec<u32>| {
                Arc::make_mut(&mut toolbox.debugger.breakable)
                    .insert(actor.clone(), lines.into_iter().collect());
            },
        );
    }

    pub(crate) fn close_source(&mut self, index: usize) {
        let open = Arc::make_mut(&mut self.open);
        if index >= open.len() {
            return;
        }
        let closed = open.remove(index);
        if self.shown.as_ref() == Some(&closed) {
            let next = open.get(index.min(open.len().saturating_sub(1))).cloned();
            self.shown.set(next);
        }
    }

    pub(crate) fn select_tab(&mut self, live: &Live, index: usize) {
        if let Some(open) = self.open.get(index).cloned() {
            self.open_source(live, &open.actor, open.formatting);
        }
    }

    fn place_caret(&mut self, line: u32, column: u32) {
        let Some(open) = (*self.shown).clone() else {
            return;
        };
        let Some(document) = self.documents.get(&(open.actor, open.formatting)) else {
            return;
        };
        let index = (line as usize)
            .saturating_sub(1)
            .min(document.line_count().saturating_sub(1));
        let span = document.content().line_range(index);
        let offset = (span.start + column as usize).min(span.end);
        document.select(offset, offset);
        document.reveal_caret();
    }

    pub(crate) fn reveal_actor(&mut self, live: &Live, actor: &ActorId, line: u32, column: u32) {
        self.open_source(live, actor, Formatting::Original);
        self.caret = Some((line, column));
        self.place_caret(line, column);
    }

    pub(crate) fn reveal_url(&mut self, live: &Live, url: &str, line: u32, column: u32) {
        let found = self
            .sources
            .iter()
            .find(|source| source.url.as_deref() == Some(url))
            .map(|source| source.actor.clone());
        match found {
            Some(actor) => self.reveal_actor(live, &actor, line, column),
            None => self.pending_reveal = Some((url.to_owned(), line, column)),
        }
    }

    pub(crate) fn current_line(&self) -> Option<u32> {
        let paused = self.paused.as_ref()?;
        let location = paused.frames.get(paused.selected)?.location.as_ref()?;
        let shown = self.shown.as_ref()?;
        (location.actor == shown.actor && !shown.formatting.is_pretty()).then_some(location.line)
    }

    pub(crate) fn breakpoints_in(&self, actor: &ActorId) -> Vec<(u32, &Breakpoint)> {
        let Some(source) = self.source(actor) else {
            return Vec::new();
        };
        self.breakpoints
            .iter()
            .filter(|breakpoint| breakpoint.in_source(source))
            .map(|breakpoint| (breakpoint.location.line, breakpoint))
            .collect()
    }

    pub(crate) fn toggle_breakpoint(
        &mut self,
        live: &Live,
        actor: &ActorId,
        line: u32,
        options: Option<BreakpointOptions>,
    ) {
        let Some(source) = self.source(actor).cloned() else {
            return;
        };
        if let Some(at) = self
            .breakpoints
            .iter()
            .position(|breakpoint| breakpoint.matches(&source, line))
            && options.is_none()
        {
            let removed = Arc::make_mut(&mut self.breakpoints).remove(at);
            if let Some(list) = &self.breakpoint_list {
                live.run(list.remove(&removed.location), |_, ()| {});
            }
            return;
        }
        let Some(thread) = self.thread.clone() else {
            return;
        };
        let options = options.unwrap_or_default();
        let label = self
            .documents
            .get(&(actor.clone(), Formatting::Original))
            .map(|document| {
                document
                    .line(line.saturating_sub(1) as usize)
                    .trim()
                    .to_owned()
            })
            .unwrap_or_default();
        let url = source.url.clone();
        let actor = actor.clone();
        live.run(
            thread
                .source(&actor)
                .breakpoint_positions(Some((line, line))),
            move |toolbox: &mut Toolbox, positions: BTreeMap<u32, Vec<u32>>| {
                let column = positions
                    .get(&line)
                    .and_then(|columns| columns.first().copied());
                let location = BreakpointLocation {
                    url: url.clone(),
                    source: match url {
                        Some(_) => None,
                        None => Some(actor.clone()),
                    },
                    line,
                    column,
                };
                let breakpoint = Breakpoint {
                    location: location.clone(),
                    options: options.clone(),
                    enabled: true,
                    label: label.clone(),
                };
                let debugger = &mut toolbox.debugger;
                let breakpoints = Arc::make_mut(&mut debugger.breakpoints);
                breakpoints.retain(|known| {
                    known.location.line != line
                        || known.location.url != location.url
                        || known.location.source != location.source
                });
                breakpoints.push(breakpoint);
                if let (Some(list), Some(live)) =
                    (debugger.breakpoint_list.clone(), toolbox.live().cloned())
                {
                    live.run(list.set(&location, &options), |_, ()| {});
                }
            },
        );
    }

    pub(crate) fn set_breakpoint_enabled(&mut self, live: &Live, index: usize, enabled: bool) {
        let Some(list) = self.breakpoint_list.clone() else {
            return;
        };
        let breakpoints = Arc::make_mut(&mut self.breakpoints);
        let Some(breakpoint) = breakpoints.get_mut(index) else {
            return;
        };
        breakpoint.enabled = enabled;
        match enabled {
            true => live.run(
                list.set(&breakpoint.location, &breakpoint.options),
                |_, ()| {},
            ),
            false => live.run(list.remove(&breakpoint.location), |_, ()| {}),
        }
    }

    pub(crate) fn remove_breakpoint(&mut self, live: &Live, index: usize) {
        if index >= self.breakpoints.len() {
            return;
        }
        let removed = Arc::make_mut(&mut self.breakpoints).remove(index);
        if let Some(list) = &self.breakpoint_list
            && removed.enabled
        {
            live.run(list.remove(&removed.location), |_, ()| {});
        }
    }

    pub(crate) fn remove_all_breakpoints(&mut self, live: &Live) {
        let removed = std::mem::take(Arc::make_mut(&mut self.breakpoints));
        if let Some(list) = &self.breakpoint_list {
            for breakpoint in removed.into_iter().filter(|breakpoint| breakpoint.enabled) {
                live.run(list.remove(&breakpoint.location), |_, ()| {});
            }
        }
    }

    pub(crate) fn begin_breakpoint_edit(
        &mut self,
        actor: &ActorId,
        line: u32,
        kind: BreakpointKind,
    ) {
        let existing = self.source(actor).cloned().and_then(|source| {
            self.breakpoints
                .iter()
                .find(|breakpoint| breakpoint.matches(&source, line))
                .cloned()
        });
        let text = match (kind, existing) {
            (BreakpointKind::Conditional, Some(breakpoint)) => {
                breakpoint.options.condition.unwrap_or_default()
            }
            (BreakpointKind::Log, Some(breakpoint)) => {
                breakpoint.options.log_value.unwrap_or_default()
            }
            _ => String::new(),
        };
        self.edit.set(Some(BreakpointEdit {
            source: actor.clone(),
            line,
            kind,
            document: TextDocument::new(text),
        }));
    }

    pub(crate) fn commit_breakpoint_edit(&mut self, live: &Live) {
        let Some(edit) = (*self.edit).clone() else {
            return;
        };
        self.edit.set(None);
        let text = edit.document.text();
        let options = match (edit.kind, text.trim().is_empty()) {
            (_, true) => BreakpointOptions::default(),
            (BreakpointKind::Log, false) => BreakpointOptions {
                condition: None,
                log_value: Some(text),
            },
            (_, false) => BreakpointOptions {
                condition: Some(text),
                log_value: None,
            },
        };
        self.toggle_breakpoint(live, &edit.source, edit.line, Some(options));
    }

    pub(crate) fn cancel_breakpoint_edit(&mut self) {
        self.edit.set(None);
    }

    pub(crate) fn set_pause_on_exceptions(&mut self, live: &Live, pause: bool, caught: bool) {
        self.pause_exceptions.set(pause);
        self.pause_caught.set(caught);
        if let Some(configuration) = &self.thread_configuration {
            live.run(
                configuration.pause_on_exceptions(pause, !caught),
                |_, ()| {},
            );
        }
    }

    pub(crate) fn toggle_skip(&mut self, live: &Live) {
        let skip = !*self.skip;
        self.skip.set(skip);
        if let Some(thread) = &self.thread {
            live.run(thread.skip_breakpoints(skip), |_, ()| {});
        }
    }

    pub(crate) fn add_watch(&mut self) -> bool {
        let expression = self.watch_input.text().trim().to_owned();
        if expression.is_empty() {
            return false;
        }
        self.watch_input.reset("");
        let id = self.next_watch;
        self.next_watch += 1;
        Arc::make_mut(&mut self.watches).push(Watch {
            id,
            expression,
            value: None,
            failed: false,
        });
        true
    }

    pub(crate) fn remove_watch(&mut self, id: u64) {
        Arc::make_mut(&mut self.watches).retain(|watch| watch.id != id);
    }

    pub(crate) fn watched(&mut self, id: u64, result: EvaluationResult) {
        let watches = Arc::make_mut(&mut self.watches);
        let Some(watch) = watches.iter_mut().find(|watch| watch.id == id) else {
            return;
        };
        match &result.exception {
            Some(exception) => {
                watch.failed = true;
                watch.value = Some(reps::render(exception, Mode::Short));
            }
            None => {
                watch.failed = false;
                watch.value = Some(reps::render(&result.result, Mode::Short));
            }
        }
    }

    pub(crate) fn add_xhr(&mut self, live: &Live) {
        let path = self.xhr_input.text().trim().to_owned();
        self.xhr_input.reset("");
        if Arc::make_mut(&mut self.xhr).contains(&path) {
            return;
        }
        Arc::make_mut(&mut self.xhr).push(path.clone());
        if let Some(list) = &self.breakpoint_list {
            live.run(list.set_xhr(&path, "ANY"), |_, ()| {});
        }
    }

    pub(crate) fn remove_xhr(&mut self, live: &Live, path: &str) {
        Arc::make_mut(&mut self.xhr).retain(|known| known != path);
        if let Some(list) = &self.breakpoint_list {
            live.run(list.remove_xhr(path, "ANY"), |_, ()| {});
        }
    }

    pub(crate) fn toggle_event_breakpoint(&mut self, live: &Live, id: &str) {
        let active = Arc::make_mut(&mut self.active_events);
        if !active.remove(id) {
            active.insert(id.to_owned());
        }
        let ids: Vec<String> = active.iter().cloned().collect();
        if let Some(list) = &self.breakpoint_list {
            live.run(list.set_event_breakpoints(&ids), |_, ()| {});
        }
    }

    pub(crate) fn blackbox(&mut self, live: &Live, actor: &ActorId) {
        let Some(thread) = self.thread.clone() else {
            return;
        };
        let Some(source) = self.source(actor).cloned() else {
            return;
        };
        let blackboxed = !source.is_black_boxed;
        let target = actor.clone();
        live.run(
            thread.source(actor).blackbox(blackboxed),
            move |toolbox: &mut Toolbox, ()| {
                let sources = Arc::make_mut(&mut toolbox.debugger.sources);
                if let Some(source) = sources.iter_mut().find(|source| source.actor == target) {
                    source.is_black_boxed = blackboxed;
                }
            },
        );
    }

    pub(crate) fn toggle_folder(&mut self, folder: &str) {
        let folders = Arc::make_mut(&mut self.expanded_folders);
        if !folders.remove(folder) {
            folders.insert(folder.to_owned());
        }
    }

    pub(crate) fn toggle_section(&mut self, section: &'static str) {
        let sections = Arc::make_mut(&mut self.collapsed_sections);
        if !sections.remove(section) {
            sections.insert(section);
        }
    }

    pub(crate) fn set_ratios(&mut self, first: Option<f32>, second: Option<f32>) {
        let (left, right) = *self.ratios;
        self.ratios
            .set((first.unwrap_or(left), second.unwrap_or(right)));
    }
}

pub(crate) fn source_label(source: &SourceForm) -> String {
    match &source.url {
        Some(url) if !url.is_empty() => url.clone(),
        _ => format!(
            "(source {})",
            source.actor.as_str().rsplit('/').next().unwrap_or_default()
        ),
    }
}

impl Toolbox {
    pub(crate) fn refresh_watches(&mut self) {
        let Some(live) = self.live().cloned() else {
            return;
        };
        let frame = self.debugger.selected_frame_actor();
        for (id, expression) in self.debugger.watches() {
            self.console.watch(&live, id, &expression, frame.clone());
        }
    }
}
