mod animations;
mod changes;
mod computed;
mod fonts;
mod layout;
mod markup;
mod rewrite;
mod rules;
mod view;

use std::collections::HashMap;
use std::sync::Arc;

use browser_devtools::{
    ActorEvent, ActorId, AdjacentPosition, AnimationChange, AnimationPlayer, AppliedStyle,
    AttributeChange, Children, ComputedValue, DisconnectedNode, EventListenerInfo, FontFace,
    GridForm, Highlighter, HighlighterKind, Inspector, Layout, MatchedSelectors, NodeForm,
    PageStyle, ResourceChange, StyleFilter, StyleSheetForm, TargetForm, Walker,
};
use rikka_app::prelude::*;
use rikka_web::NodeReference;
use serde_json::{Map, Value, json};

use crate::live::Live;
use crate::toolbox::Toolbox;

pub(crate) use markup::Markup;
pub(crate) use view::view;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Sidebar {
    #[default]
    Rules,
    Layout,
    Computed,
    Changes,
    Fonts,
    Animations,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Picker {
    #[default]
    Idle,
    AwaitingWalker,
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeclarationField {
    Name,
    Value,
}

#[derive(Clone, Debug)]
pub(crate) enum Edit {
    Attributes {
        node: ActorId,
        document: TextDocument,
    },
    Text {
        node: ActorId,
        document: TextDocument,
    },
    Html {
        node: ActorId,
        document: TextDocument,
    },
    Insert {
        node: ActorId,
        document: TextDocument,
    },
    Declaration {
        rule: ActorId,
        index: Option<usize>,
        field: DeclarationField,
        document: TextDocument,
        name: String,
    },
    Selector {
        rule: ActorId,
        document: TextDocument,
    },
    Class {
        document: TextDocument,
    },
}

impl PartialEq for Edit {
    fn eq(&self, other: &Edit) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
            && self.document().same(other.document())
    }
}

impl Edit {
    pub(crate) fn document(&self) -> &TextDocument {
        match self {
            Edit::Attributes { document, .. }
            | Edit::Text { document, .. }
            | Edit::Html { document, .. }
            | Edit::Insert { document, .. }
            | Edit::Declaration { document, .. }
            | Edit::Selector { document, .. }
            | Edit::Class { document } => document,
        }
    }
}

pub(crate) const PSEUDO_CLASSES: [&str; 7] = [
    ":hover",
    ":active",
    ":focus",
    ":focus-visible",
    ":focus-within",
    ":visited",
    ":target",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BoxModel {
    pub(crate) layout: Map<String, Value>,
    pub(crate) flexbox: Option<Value>,
    pub(crate) grids: Vec<GridForm>,
}

#[derive(State)]
pub(crate) struct InspectorPanel {
    #[untracked]
    inspector: Option<Inspector>,
    #[untracked]
    walker: Option<Walker>,
    #[untracked]
    walkers: Vec<Walker>,
    #[untracked]
    page_style: Option<PageStyle>,
    #[untracked]
    highlighter: Option<Highlighter>,
    #[untracked]
    page_highlighters: HashMap<&'static str, Highlighter>,
    #[untracked]
    grid_highlighters: HashMap<ActorId, Highlighter>,
    #[untracked]
    layout_front: Option<Layout>,
    #[untracked]
    frames: HashMap<u64, TargetForm>,
    #[untracked]
    pending_reveal: Option<ActorId>,
    #[untracked]
    search: TextDocument,
    #[untracked]
    filter: TextDocument,
    #[untracked]
    computed_filter: TextDocument,
    markup: Tracked<Arc<Markup>>,
    selected: Tracked<Option<ActorId>>,
    hovered: Tracked<Option<ActorId>>,
    picker: Tracked<Picker>,
    results: Tracked<Arc<Vec<ActorId>>>,
    result_at: Tracked<usize>,
    sidebar: Tracked<Sidebar>,
    sidebar_ratio: Tracked<f32>,
    applied: Tracked<Arc<Vec<AppliedStyle>>>,
    computed: Tracked<Arc<Vec<(String, ComputedValue)>>>,
    browser_styles: Tracked<bool>,
    matched: Tracked<Arc<HashMap<String, MatchedSelectors>>>,
    box_model: Tracked<Arc<BoxModel>>,
    fonts: Tracked<Arc<Vec<FontFace>>>,
    all_fonts: Tracked<Option<Arc<Vec<FontFace>>>>,
    changes: Tracked<Arc<Vec<Value>>>,
    players: Tracked<Arc<Vec<AnimationPlayer>>>,
    listeners: Tracked<Option<(ActorId, Arc<Vec<EventListenerInfo>>)>>,
    sheets: Tracked<Arc<HashMap<String, StyleSheetForm>>>,
    edit: Tracked<Option<Edit>>,
    pseudo: Tracked<bool>,
    classes: Tracked<bool>,
    grids_shown: Tracked<Arc<Vec<ActorId>>>,
    flexbox_shown: Tracked<bool>,
}

impl InspectorPanel {
    pub(crate) fn new() -> InspectorPanel {
        InspectorPanel {
            inspector: None,
            walker: None,
            walkers: Vec::new(),
            page_style: None,
            highlighter: None,
            page_highlighters: HashMap::new(),
            grid_highlighters: HashMap::new(),
            layout_front: None,
            frames: HashMap::new(),
            pending_reveal: None,
            search: TextDocument::new(""),
            filter: TextDocument::new(""),
            computed_filter: TextDocument::new(""),
            markup: Tracked::new(Arc::new(Markup::default())),
            selected: Tracked::new(None),
            hovered: Tracked::new(None),
            picker: Tracked::new(Picker::Idle),
            results: Tracked::new(Arc::new(Vec::new())),
            result_at: Tracked::new(0),
            sidebar: Tracked::new(Sidebar::Rules),
            sidebar_ratio: Tracked::new(0.55),
            applied: Tracked::new(Arc::new(Vec::new())),
            computed: Tracked::new(Arc::new(Vec::new())),
            browser_styles: Tracked::new(false),
            matched: Tracked::new(Arc::new(HashMap::new())),
            box_model: Tracked::new(Arc::new(BoxModel::default())),
            fonts: Tracked::new(Arc::new(Vec::new())),
            all_fonts: Tracked::new(None),
            changes: Tracked::new(Arc::new(Vec::new())),
            players: Tracked::new(Arc::new(Vec::new())),
            listeners: Tracked::new(None),
            sheets: Tracked::new(Arc::new(HashMap::new())),
            edit: Tracked::new(None),
            pseudo: Tracked::new(false),
            classes: Tracked::new(false),
            grids_shown: Tracked::new(Arc::new(Vec::new())),
            flexbox_shown: Tracked::new(false),
        }
    }

    pub(crate) fn selected_actor(&self) -> Option<ActorId> {
        (*self.selected).clone()
    }

    pub(crate) fn selected_node(&self) -> Option<&NodeForm> {
        self.markup.node(self.selected.as_ref()?)
    }

    pub(crate) fn document_element(&self) -> Option<ActorId> {
        let root = self.markup.root()?;
        self.markup
            .children_of(root)?
            .ids
            .iter()
            .find(|child| {
                self.markup
                    .node(child)
                    .is_some_and(|form| form.is_document_element)
            })
            .cloned()
    }

    pub(crate) fn attach(&mut self, live: &Live) {
        let Some(inspector) = live.inspector() else {
            return;
        };
        self.inspector = Some(inspector.clone());
        self.markup.set(Arc::new(Markup::default()));
        self.selected.set(None);
        self.walkers.clear();
        let fetch = inspector.walker();
        let style = inspector.page_style();
        let highlighter = inspector.highlighter(HighlighterKind::BoxModel);
        let animations = live.animations();
        live.run(
            async move {
                let (walker, root) = fetch.await?;
                let style = style.await?;
                let highlighter = highlighter.await.ok().flatten();
                let layout = walker.layout().await.ok();
                walker.watch_root_node().await?;
                if let Some(animations) = animations
                    && let Err(error) = animations.set_walker(walker.actor()).await
                {
                    tracing::debug!(%error, "animations are unavailable for this page");
                }
                Ok((walker, root, style, highlighter, layout))
            },
            |toolbox: &mut Toolbox, (walker, root, style, highlighter, layout)| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                toolbox
                    .inspector
                    .walker_ready(&live, walker, root, style, highlighter, layout);
            },
        );
    }

    fn walker_ready(
        &mut self,
        live: &Live,
        walker: Walker,
        root: NodeForm,
        style: PageStyle,
        highlighter: Option<Highlighter>,
        layout: Option<Layout>,
    ) {
        self.walkers = vec![walker.clone()];
        self.walker = Some(walker);
        self.page_style = Some(style);
        self.highlighter = highlighter;
        self.layout_front = layout;
        self.root_available(live, root);
        if *self.picker == Picker::AwaitingWalker {
            self.start_picking(live);
        }
    }

    fn root_available(&mut self, live: &Live, root: NodeForm) {
        let root_actor = root.actor.clone();
        self.markup.set(Arc::new(Markup::new(root)));
        self.load_children(live, &root_actor, None);
        let Some(walker) = self.walker.clone() else {
            return;
        };
        let pending = self.pending_reveal.take();
        live.run(
            walker.document_element(),
            move |toolbox: &mut Toolbox, element: Option<NodeForm>| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                let panel = &mut toolbox.inspector;
                if let Some(element) = element {
                    let actor = element.actor.clone();
                    Arc::make_mut(&mut panel.markup).insert(element);
                    if pending.is_none() && panel.selected.is_none() {
                        panel.select_actor(&live, &actor, false);
                        panel.expand(&live, &actor);
                    }
                }
                if let Some(pending) = &pending {
                    panel.reveal_actor(&live, pending);
                }
            },
        );
    }

    pub(crate) fn detach(&mut self) {
        if let Some(highlighter) = self.highlighter.take() {
            highlighter.finalize();
        }
        for (_, highlighter) in self.page_highlighters.drain() {
            highlighter.finalize();
        }
        for (_, highlighter) in self.grid_highlighters.drain() {
            highlighter.finalize();
        }
        self.walker = None;
        self.walkers.clear();
        self.frames.clear();
        self.page_style = None;
        self.picker.set(Picker::Idle);
    }

    pub(crate) fn will_navigate(&mut self, live: &Live) {
        self.stop_picking(live);
        self.hovered.set(None);
        self.listeners.set(None);
        self.edit.set(None);
    }

    pub(crate) fn frame_available(&mut self, target: &TargetForm) {
        if let Some(context) = target.browsing_context_id {
            self.frames.insert(context, target.clone());
        }
    }

    pub(crate) fn frame_destroyed(&mut self, actor: &str) {
        self.frames
            .retain(|_, target| target.actor.as_str() != actor);
    }

    fn walker_for(&self, node: &ActorId) -> Option<Walker> {
        let prefix = node.as_str().rsplit_once('/').map(|(prefix, _)| prefix)?;
        self.walkers
            .iter()
            .find(|walker| {
                walker
                    .actor()
                    .as_str()
                    .rsplit_once('/')
                    .map(|(walker_prefix, _)| walker_prefix)
                    == Some(prefix)
            })
            .cloned()
            .or_else(|| self.walker.clone())
    }

    fn load_children(&mut self, live: &Live, parent: &ActorId, center: Option<ActorId>) {
        if let Some(node) = self.markup.node(parent)
            && node.use_child_target_to_fetch_children
        {
            self.load_frame_document(live, parent.clone(), node.browsing_context_id);
            return;
        }
        let Some(walker) = self.walker_for(parent) else {
            return;
        };
        let parent = parent.clone();
        let fetch = walker.children(&parent, markup::PAGE, center.as_ref());
        live.run(fetch, move |toolbox: &mut Toolbox, children: Children| {
            Arc::make_mut(&mut toolbox.inspector.markup).set_children(&parent, children);
        });
    }

    fn load_frame_document(&mut self, live: &Live, parent: ActorId, context: Option<u64>) {
        let Some(target) = context
            .and_then(|context| self.frames.get(&context))
            .cloned()
        else {
            return;
        };
        let Some(actor) = target.scoped("inspectorActor") else {
            return;
        };
        let inspector = Inspector::new(live.client(), actor);
        live.run(
            inspector.walker(),
            move |toolbox: &mut Toolbox, (walker, root): (Walker, NodeForm)| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                let panel = &mut toolbox.inspector;
                panel.walkers.push(walker);
                let root_actor = root.actor.clone();
                Arc::make_mut(&mut panel.markup).set_children(
                    &parent,
                    Children {
                        nodes: vec![root],
                        has_first: true,
                        has_last: true,
                    },
                );
                Arc::make_mut(&mut panel.markup).expand(&root_actor);
                panel.load_children(&live, &root_actor, None);
            },
        );
    }

    pub(crate) fn load_more(&mut self, live: &Live, parent: &ActorId, before: bool) {
        let Some(walker) = self.walker_for(parent) else {
            return;
        };
        let Some(list) = self.markup.children_of(parent) else {
            return;
        };
        let anchor = match before {
            true => list.ids.first().cloned(),
            false => list.ids.last().cloned(),
        };
        let Some(anchor) = anchor else {
            return;
        };
        let parent = parent.clone();
        let fetch = walker.children(&parent, markup::PAGE, Some(&anchor));
        live.run(fetch, move |toolbox: &mut Toolbox, children: Children| {
            Arc::make_mut(&mut toolbox.inspector.markup)
                .extend_children(&parent, children, !before);
        });
    }

    pub(crate) fn expand(&mut self, live: &Live, actor: &ActorId) {
        if Arc::make_mut(&mut self.markup).expand(actor) {
            self.load_children(live, actor, None);
        }
    }

    pub(crate) fn toggle(&mut self, live: &Live, actor: &ActorId) {
        match self.markup.is_expanded(actor) {
            true => Arc::make_mut(&mut self.markup).collapse(actor),
            false => self.expand(live, actor),
        }
    }

    pub(crate) fn expand_all(&mut self, live: &Live, actor: &ActorId) {
        self.expand(live, actor);
        if let Some(children) = self.markup.children_of(actor).map(|list| list.ids.clone()) {
            for child in children {
                if self.markup.node(&child).is_some_and(markup::is_expandable) {
                    self.expand_all(live, &child);
                }
            }
        }
    }

    pub(crate) fn collapse_all(&mut self, actor: &ActorId) {
        Arc::make_mut(&mut self.markup).collapse_all(actor);
    }

    pub(crate) fn select_actor(&mut self, live: &Live, actor: &ActorId, reveal: bool) {
        if reveal {
            for ancestor in self.markup.ancestors(actor).into_iter().rev() {
                self.expand(live, &ancestor);
            }
        }
        if self.selected.as_ref() == Some(actor) {
            return;
        }
        self.selected.set(Some(actor.clone()));
        self.listeners.set(None);
        self.refresh_sidebar(live);
    }

    pub(crate) fn reveal(&mut self, live: &Live, found: DisconnectedNode) {
        let actor = self.show(live, found);
        self.select_actor(live, &actor, false);
    }

    fn show(&mut self, live: &Live, found: DisconnectedNode) -> ActorId {
        let actor = found.node.actor.clone();
        let markup = Arc::make_mut(&mut self.markup);
        markup.adopt_parents(found.new_parents);
        markup.insert(found.node);
        let ancestors = self.markup.ancestors(&actor);
        for ancestor in ancestors.iter().rev() {
            let needs = Arc::make_mut(&mut self.markup).expand(ancestor);
            if needs {
                self.load_children(live, ancestor, Some(actor.clone()));
            }
        }
        if let Some(parent) = ancestors.first()
            && self
                .markup
                .children_of(parent)
                .is_some_and(|list| !list.ids.contains(&actor))
        {
            self.load_children(live, parent, Some(actor.clone()));
        }
        actor
    }

    pub(crate) fn reveal_actor(&mut self, live: &Live, actor: &ActorId) {
        if self.walker.is_none() {
            self.pending_reveal = Some(actor.clone());
            return;
        }
        if self.markup.node(actor).is_some() {
            self.select_actor(live, actor, true);
            return;
        }
        let Some(walker) = self.walker.clone() else {
            return;
        };
        live.run(
            walker.node_from_actor(actor, &[]),
            |toolbox: &mut Toolbox, found: Option<DisconnectedNode>| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                if let Some(found) = found {
                    toolbox.inspector.reveal(&live, found);
                }
            },
        );
    }

    pub(crate) fn inspect_reference(&mut self, live: &Live, reference: NodeReference) {
        let Some(walker) = self.walker.clone() else {
            let walker = live.inspector().map(|inspector| inspector.walker());
            let Some(walker) = walker else {
                return;
            };
            live.run(
                async move {
                    let (walker, _) = walker.await?;
                    walker.node_from_reference(json!(reference)).await
                },
                |toolbox: &mut Toolbox, found: Option<DisconnectedNode>| {
                    if let Some(found) = found {
                        toolbox.inspector.pending_reveal = Some(found.node.actor);
                    }
                },
            );
            return;
        };
        live.run(
            walker.node_from_reference(json!(reference)),
            |toolbox: &mut Toolbox, found: Option<DisconnectedNode>| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                if let Some(found) = found {
                    toolbox.inspector.reveal(&live, found);
                }
            },
        );
    }

    pub(crate) fn is_picking(&self) -> bool {
        *self.picker != Picker::Idle
    }

    pub(crate) fn toggle_picking(&mut self, live: &Live) {
        match *self.picker {
            Picker::Idle => self.start_picking(live),
            Picker::AwaitingWalker | Picker::Active => self.stop_picking(live),
        }
    }

    fn start_picking(&mut self, live: &Live) {
        let Some(walker) = self.walker.clone() else {
            self.picker.set(Picker::AwaitingWalker);
            return;
        };
        self.picker.set(Picker::Active);
        live.run(walker.pick(), |_, ()| {});
    }

    fn stop_picking(&mut self, live: &Live) {
        if *self.picker == Picker::Active
            && let Some(walker) = self.walker.clone()
        {
            live.run(walker.cancel_pick(), |_, ()| {});
        }
        self.picking_ended(live);
    }

    fn picking_ended(&mut self, live: &Live) {
        self.picker.set(Picker::Idle);
        self.highlight(live, None);
    }

    pub(crate) fn highlight(&mut self, live: &Live, actor: Option<&ActorId>) {
        if self.hovered.as_ref() == actor {
            return;
        }
        self.hovered.set(actor.cloned());
        let Some(highlighter) = self.highlighter.clone() else {
            return;
        };
        match actor {
            Some(actor) => live.run(highlighter.show(Some(actor), json!({})), |_, ()| {}),
            None => live.run(highlighter.hide(), |_, ()| {}),
        }
    }

    pub(crate) fn toggle_page_highlighter(&mut self, live: &Live, kind: HighlighterKind, on: bool) {
        if let Some(highlighter) = self.page_highlighters.get(kind.name()).cloned() {
            match on {
                true => live.run(highlighter.show(None, json!({})), |_, ()| {}),
                false => live.run(highlighter.hide(), |_, ()| {}),
            }
            return;
        }
        if !on {
            return;
        }
        let Some(inspector) = self.inspector.clone() else {
            return;
        };
        live.run(
            inspector.highlighter(kind),
            move |toolbox: &mut Toolbox, highlighter: Option<Highlighter>| {
                let Some(highlighter) = highlighter else {
                    return;
                };
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                live.run(highlighter.show(None, json!({})), |_, ()| {});
                toolbox
                    .inspector
                    .page_highlighters
                    .insert(kind.name(), highlighter);
            },
        );
    }

    pub(crate) fn search(&mut self, live: &Live) {
        let query = self.search.text();
        if query.trim().is_empty() {
            self.results.set(Arc::new(Vec::new()));
            return;
        }
        if !self.results.is_empty() {
            let next = (*self.result_at + 1) % self.results.len();
            self.result_at.set(next);
            let actor = self.results[next].clone();
            self.select_actor(live, &actor, true);
            return;
        }
        let Some(walker) = self.walker.clone() else {
            return;
        };
        live.run(
            async move {
                let list = walker.search(&query).await?;
                let items = list.items(0, list.length.min(500)).await?;
                list.release();
                Ok(items)
            },
            |toolbox: &mut Toolbox, found: Vec<DisconnectedNode>| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                let panel = &mut toolbox.inspector;
                let actors: Vec<ActorId> =
                    found.iter().map(|found| found.node.actor.clone()).collect();
                panel.results.set(Arc::new(actors));
                panel.result_at.set(0);
                if let Some(first) = found.into_iter().next() {
                    panel.reveal(&live, first);
                }
            },
        );
    }

    pub(crate) fn search_changed(&mut self) {
        self.results.set(Arc::new(Vec::new()));
        self.result_at.set(0);
    }

    pub(crate) fn event(
        &mut self,
        live: &Live,
        event: &ActorEvent,
    ) -> Option<browser_devtools::Result<()>> {
        let walker = self
            .walkers
            .iter()
            .find(|walker| *walker.actor() == event.actor)
            .cloned();
        if let Some(walker) = walker {
            return Some(self.walker_event(live, &walker, event));
        }
        if let Some(animations) = live.animations()
            && *animations.actor() == event.actor
            && event.kind == "mutations"
        {
            self.animation_changes(AnimationChange::from_event(&event.packet));
            return Some(Ok(()));
        }
        if (event.kind == "styleSheetUpdated" || event.kind == "ruleUpdated")
            && self
                .page_style
                .as_ref()
                .is_some_and(|style| *style.actor() == event.actor)
        {
            self.refresh_sidebar(live);
            return Some(Ok(()));
        }
        None
    }

    fn walker_event(
        &mut self,
        live: &Live,
        walker: &Walker,
        event: &ActorEvent,
    ) -> browser_devtools::Result<()> {
        match event.kind.as_str() {
            "newMutations" => {
                let walker = walker.clone();
                live.run(
                    walker.mutations(),
                    |toolbox: &mut Toolbox, mutations: Vec<browser_devtools::Mutation>| {
                        let Some(live) = toolbox.live().cloned() else {
                            return;
                        };
                        toolbox.inspector.mutated(&live, mutations);
                    },
                );
            }
            "root-available" if self.walker.as_ref() == Some(walker) => {
                let root: NodeForm = event.field("node")?;
                if root.parent.is_none() {
                    self.selected.set(None);
                    self.root_available(live, root);
                }
            }
            "pickerNodeHovered" => {
                let actor = self.show(live, event.field("node")?);
                self.highlight(live, Some(&actor));
            }
            "pickerNodePreviewed" => self.reveal(live, event.field("node")?),
            "pickerNodePicked" => {
                self.picking_ended(live);
                self.reveal(live, event.field("node")?);
            }
            "pickerNodeCanceled" => self.picking_ended(live),
            _ => {}
        }
        Ok(())
    }

    fn mutated(&mut self, live: &Live, mutations: Vec<browser_devtools::Mutation>) {
        let mut reload = Vec::new();
        let mut restyle = false;
        {
            let markup = Arc::make_mut(&mut self.markup);
            for mutation in &mutations {
                if let Some(target) = markup.apply(mutation) {
                    reload.push(target);
                }
                if matches!(
                    mutation,
                    browser_devtools::Mutation::Attribute { .. }
                        | browser_devtools::Mutation::PseudoClassLock { .. }
                ) && self.selected.as_ref() == Some(mutation.target())
                {
                    restyle = true;
                }
            }
        }
        reload.dedup();
        for target in reload {
            self.load_children(live, &target, None);
        }
        if let Some(selected) = (*self.selected).clone()
            && self.markup.node(&selected).is_none()
        {
            self.selected.set(None);
        }
        if restyle {
            self.refresh_sidebar(live);
        }
    }

    pub(crate) fn style_sheets(&mut self, change: &ResourceChange) {
        match change {
            ResourceChange::Available(_, sheets) => {
                let mut map = HashMap::clone(&self.sheets);
                for sheet in sheets.iter().filter_map(StyleSheetForm::from_resource) {
                    map.insert(sheet.resource_id.clone(), sheet);
                }
                self.sheets.set(Arc::new(map));
            }
            ResourceChange::Destroyed(_, ids) => {
                let mut map = HashMap::clone(&self.sheets);
                for id in ids {
                    if let Some(id) = id.as_str() {
                        map.remove(id);
                    }
                }
                self.sheets.set(Arc::new(map));
            }
            ResourceChange::Updated(..) => {}
        }
    }

    pub(crate) fn css_changes(&mut self, change: &ResourceChange) {
        if let ResourceChange::Available(_, changes) = change {
            let mut all = Vec::clone(&self.changes);
            all.extend(changes.iter().cloned());
            self.changes.set(Arc::new(all));
        }
    }

    pub(crate) fn clear_changes(&mut self) {
        self.changes.set(Arc::new(Vec::new()));
    }

    pub(crate) fn set_sidebar(&mut self, live: &Live, sidebar: Sidebar) {
        if *self.sidebar == sidebar {
            return;
        }
        self.sidebar.set(sidebar);
        self.refresh_sidebar(live);
    }

    pub(crate) fn refresh_sidebar(&mut self, live: &Live) {
        let (Some(node), Some(style)) = ((*self.selected).clone(), self.page_style.clone()) else {
            return;
        };
        if !self.markup.node(&node).is_some_and(NodeForm::is_element) {
            self.applied.set(Arc::new(Vec::new()));
            self.computed.set(Arc::new(Vec::new()));
            return;
        }
        match *self.sidebar {
            Sidebar::Rules => self.load_rules(live, &style, &node),
            Sidebar::Computed => self.load_computed(live, &style, &node),
            Sidebar::Layout => self.load_layout(live, &style, &node),
            Sidebar::Fonts => self.load_fonts(live, &style, &node),
            Sidebar::Animations => self.load_animations(live, &node),
            Sidebar::Changes => {}
        }
    }

    fn style_filter(&self) -> StyleFilter {
        match *self.browser_styles {
            true => StyleFilter::UserAgent,
            false => StyleFilter::User,
        }
    }

    fn load_rules(&mut self, live: &Live, style: &PageStyle, node: &ActorId) {
        let filter = self.style_filter();
        let expected = node.clone();
        live.run(
            style.applied(node, filter),
            move |toolbox: &mut Toolbox, applied: Vec<AppliedStyle>| {
                if toolbox.inspector.selected.as_ref() == Some(&expected) {
                    toolbox.inspector.applied.set(Arc::new(applied));
                }
            },
        );
    }

    fn load_computed(&mut self, live: &Live, style: &PageStyle, node: &ActorId) {
        let filter = self.style_filter();
        let expected = node.clone();
        live.run(
            style.computed(node, filter),
            move |toolbox: &mut Toolbox, computed: Map<String, Value>| {
                if toolbox.inspector.selected.as_ref() != Some(&expected) {
                    return;
                }
                let mut values: Vec<(String, ComputedValue)> = computed
                    .into_iter()
                    .filter_map(|(name, value)| Some((name, serde_json::from_value(value).ok()?)))
                    .collect();
                values.sort_by_key(|value| sort_property(&value.0));
                toolbox.inspector.computed.set(Arc::new(values));
                toolbox.inspector.matched.set(Arc::new(HashMap::new()));
            },
        );
    }

    pub(crate) fn toggle_matched(&mut self, live: &Live, property: &str) {
        if self.matched.contains_key(property) {
            let mut matched = HashMap::clone(&self.matched);
            matched.remove(property);
            self.matched.set(Arc::new(matched));
            return;
        }
        let (Some(node), Some(style)) = ((*self.selected).clone(), self.page_style.clone()) else {
            return;
        };
        let filter = self.style_filter();
        let name = property.to_owned();
        live.run(
            style.matched_selectors(&node, property, filter),
            move |toolbox: &mut Toolbox, found: MatchedSelectors| {
                let mut matched = HashMap::clone(&toolbox.inspector.matched);
                matched.insert(name.clone(), found);
                toolbox.inspector.matched.set(Arc::new(matched));
            },
        );
    }

    fn load_layout(&mut self, live: &Live, style: &PageStyle, node: &ActorId) {
        let layout = style.layout(node);
        let flexbox = self.layout_front.as_ref().map(|front| front.flexbox(node));
        let grids = self
            .layout_front
            .clone()
            .zip(self.markup.root().cloned())
            .map(|(front, root)| front.grids(&root));
        live.run(
            async move {
                let layout = layout.await?;
                let flexbox = match flexbox {
                    Some(flexbox) => flexbox.await.ok().flatten(),
                    None => None,
                };
                let grids = match grids {
                    Some(grids) => grids.await.unwrap_or_default(),
                    None => Vec::new(),
                };
                Ok(BoxModel {
                    layout,
                    flexbox,
                    grids,
                })
            },
            |toolbox: &mut Toolbox, model: BoxModel| {
                toolbox.inspector.box_model.set(Arc::new(model))
            },
        );
    }

    fn load_fonts(&mut self, live: &Live, style: &PageStyle, node: &ActorId) {
        let color = palette().text.to_hex();
        let used = style.used_fonts(node, &color);
        let client = live.client().clone();
        live.run(
            async move { fonts::resolve_previews(client, used.await?).await },
            |toolbox: &mut Toolbox, fonts: Vec<FontFace>| {
                toolbox.inspector.fonts.set(Arc::new(fonts))
            },
        );
    }

    pub(crate) fn load_all_fonts(&mut self, live: &Live) {
        if self.all_fonts.is_some() {
            self.all_fonts.set(None);
            return;
        }
        let Some(style) = self.page_style.clone() else {
            return;
        };
        let color = palette().text.to_hex();
        let all = style.all_fonts(&color);
        let client = live.client().clone();
        live.run(
            async move { fonts::resolve_previews(client, all.await?).await },
            |toolbox: &mut Toolbox, fonts: Vec<FontFace>| {
                toolbox.inspector.all_fonts.set(Some(Arc::new(fonts)))
            },
        );
    }

    fn load_animations(&mut self, live: &Live, node: &ActorId) {
        let Some(animations) = live.animations() else {
            return;
        };
        live.run(
            animations.players(node),
            |toolbox: &mut Toolbox, players: Vec<AnimationPlayer>| {
                toolbox.inspector.players.set(Arc::new(players));
            },
        );
    }

    fn animation_changes(&mut self, changes: Vec<AnimationChange>) {
        let mut players = Vec::clone(&self.players);
        for change in changes {
            match change {
                AnimationChange::Added(player) => {
                    players.retain(|known| known.actor != player.actor);
                    players.push(*player);
                }
                AnimationChange::Removed(actor) => players.retain(|known| known.actor != actor),
            }
        }
        self.players.set(Arc::new(players));
    }

    pub(crate) fn set_browser_styles(&mut self, live: &Live, shown: bool) {
        self.browser_styles.set(shown);
        self.refresh_sidebar(live);
    }

    pub(crate) fn toggle_pseudo_class(&mut self, live: &Live, pseudo_class: &'static str) {
        let (Some(node), Some(walker)) = ((*self.selected).clone(), self.walker.clone()) else {
            return;
        };
        let locked = self.markup.node(&node).is_some_and(|form| {
            form.pseudo_class_locks
                .iter()
                .any(|lock| lock == pseudo_class)
        });
        let change = match locked {
            true => crate::live::boxed(walker.remove_pseudo_class_lock(&node, pseudo_class)),
            false => crate::live::boxed(walker.add_pseudo_class_lock(&node, pseudo_class)),
        };
        live.run(change, |toolbox: &mut Toolbox, ()| {
            let Some(live) = toolbox.live().cloned() else {
                return;
            };
            toolbox.inspector.refresh_sidebar(&live);
        });
    }

    pub(crate) fn begin_edit(&mut self, live: &Live, edit: EditRequest) {
        let Some(walker) = self.walker.clone() else {
            return;
        };
        match edit {
            EditRequest::Attributes(node) => {
                let text = self
                    .markup
                    .node(&node)
                    .map(|form| {
                        form.attrs
                            .iter()
                            .map(|attribute| {
                                format!(
                                    "{}=\"{}\"",
                                    attribute.name,
                                    attribute.value.replace('"', "&quot;")
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                self.edit.set(Some(Edit::Attributes {
                    node,
                    document: TextDocument::new(text),
                }));
            }
            EditRequest::Text(node) => {
                let text = self
                    .markup
                    .node(&node)
                    .and_then(|form| form.node_value.clone())
                    .unwrap_or_default();
                self.edit.set(Some(Edit::Text {
                    node,
                    document: TextDocument::new(text),
                }));
            }
            EditRequest::Html(node) => {
                let actor = node.clone();
                live.run(
                    walker.outer_html(&node),
                    move |toolbox: &mut Toolbox, html: String| {
                        toolbox.inspector.edit.set(Some(Edit::Html {
                            node: actor.clone(),
                            document: TextDocument::new(html),
                        }));
                    },
                );
            }
            EditRequest::Insert(node) => {
                self.edit.set(Some(Edit::Insert {
                    node,
                    document: TextDocument::new("<div></div>"),
                }));
            }
        }
    }

    pub(crate) fn cancel_edit(&mut self) {
        self.edit.set(None);
    }

    pub(crate) fn commit_edit(&mut self, live: &Live) {
        let Some(edit) = (*self.edit).clone() else {
            return;
        };
        self.edit.set(None);
        let text = edit.document().text();
        match edit {
            Edit::Attributes { node, .. } => {
                let old: Vec<String> = self
                    .markup
                    .node(&node)
                    .map(|form| {
                        form.attrs
                            .iter()
                            .map(|attribute| attribute.name.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                let parsed = parse_attributes(&text);
                let mut changes: Vec<AttributeChange> = old
                    .into_iter()
                    .filter(|name| !parsed.iter().any(|(parsed, _)| parsed == name))
                    .map(|name| AttributeChange { name, value: None })
                    .collect();
                changes.extend(parsed.into_iter().map(|(name, value)| AttributeChange {
                    name,
                    value: Some(value),
                }));
                if let Some(walker) = self.walker_for(&node) {
                    live.run(walker.node(&node).modify_attributes(changes), |_, ()| {});
                }
            }
            Edit::Text { node, .. } => {
                if let Some(walker) = self.walker_for(&node) {
                    live.run(walker.node(&node).set_value(&text), |_, ()| {});
                }
            }
            Edit::Html { node, .. } => {
                if let Some(walker) = self.walker_for(&node) {
                    live.run(walker.set_outer_html(&node, &text), |_, ()| {});
                }
            }
            Edit::Insert { node, .. } => {
                if let Some(walker) = self.walker_for(&node) {
                    live.run(
                        walker.insert_adjacent_html(&node, AdjacentPosition::BeforeEnd, &text),
                        |_, ()| {},
                    );
                }
            }
            Edit::Declaration { .. } | Edit::Selector { .. } | Edit::Class { .. } => {
                self.edit.set(Some(edit));
                self.commit_style_edit(live);
            }
        }
    }

    pub(crate) fn delete_node(&mut self, live: &Live, node: &ActorId) {
        let Some(walker) = self.walker_for(node) else {
            return;
        };
        let parent = self.markup.node(node).and_then(|form| form.parent.clone());
        live.run(
            walker.remove_node(node),
            move |toolbox: &mut Toolbox, next: Option<NodeForm>| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                let target = next.map(|form| form.actor).or_else(|| parent.clone());
                if let Some(target) = target {
                    toolbox.inspector.select_actor(&live, &target, false);
                }
            },
        );
    }

    pub(crate) fn duplicate_node(&mut self, live: &Live, node: &ActorId) {
        if let Some(walker) = self.walker_for(node) {
            live.run(walker.duplicate_node(node), |_, ()| {});
        }
    }

    pub(crate) fn hide_node(&mut self, node: &ActorId) {
        let Some(walker) = self.walker_for(node) else {
            return;
        };
        let hidden = self.markup.node(node).is_some_and(|form| {
            form.attrs
                .iter()
                .any(|attribute| attribute.name == "__fx-devtools-hide-shortcut__")
        });
        match hidden {
            true => walker.unhide_node(node),
            false => walker.hide_node(node),
        }
    }

    pub(crate) fn scroll_into_view(&mut self, live: &Live, node: &ActorId) {
        if let Some(walker) = self.walker_for(node) {
            live.run(walker.node(node).scroll_into_view(), |_, ()| {});
        }
    }

    pub(crate) fn copy(&mut self, live: &Live, node: &ActorId, what: Copy) {
        let Some(walker) = self.walker_for(node) else {
            return;
        };
        let front = walker.node(node);
        let copied: std::pin::Pin<
            Box<dyn std::future::Future<Output = browser_devtools::Result<String>> + Send>,
        > = match what {
            Copy::OuterHtml => Box::pin(walker.outer_html(node)),
            Copy::InnerHtml => Box::pin(walker.inner_html(node)),
            Copy::Selector => Box::pin(front.unique_selector()),
            Copy::CssPath => Box::pin(front.css_path()),
            Copy::XPath => Box::pin(front.xpath()),
        };
        live.run(copied, |_, text: String| {
            rikka_ui::clipboard::set_text(&text)
        });
    }

    pub(crate) fn show_listeners(&mut self, live: &Live, node: &ActorId) {
        if self
            .listeners
            .as_ref()
            .is_some_and(|(shown, _)| shown == node)
        {
            self.listeners.set(None);
            return;
        }
        let Some(walker) = self.walker_for(node) else {
            return;
        };
        let actor = node.clone();
        live.run(
            walker.node(node).event_listeners(),
            move |toolbox: &mut Toolbox, listeners: Vec<EventListenerInfo>| {
                toolbox
                    .inspector
                    .listeners
                    .set(Some((actor.clone(), Arc::new(listeners))));
            },
        );
    }

    pub(crate) fn toggle_grid(&mut self, live: &Live, grid: &GridForm) {
        let Some(container) = grid.container.clone() else {
            return;
        };
        let mut shown = Vec::clone(&self.grids_shown);
        if let Some(at) = shown.iter().position(|actor| *actor == container) {
            shown.remove(at);
            if let Some(highlighter) = self.grid_highlighters.remove(&container) {
                live.run(highlighter.hide(), |_, ()| {});
                highlighter.finalize();
            }
            self.grids_shown.set(Arc::new(shown));
            return;
        }
        shown.push(container.clone());
        self.grids_shown.set(Arc::new(shown));
        let Some(inspector) = self.inspector.clone() else {
            return;
        };
        let highlight = inspector.highlighter(HighlighterKind::CssGrid);
        live.run(highlight, move |toolbox: &mut Toolbox, highlighter: Option<Highlighter>| {
            let (Some(highlighter), Some(live)) = (highlighter, toolbox.live().cloned()) else {
                return;
            };
            live.run(
                highlighter.show(Some(&container), json!({ "color": "#9400FF", "showGridLineNames": true, "showGridAreasOverlay": true })),
                |_, ()| {},
            );
            toolbox.inspector.grid_highlighters.insert(container.clone(), highlighter);
        });
    }

    pub(crate) fn toggle_flexbox(&mut self, live: &Live) {
        let on = !*self.flexbox_shown;
        self.flexbox_shown.set(on);
        let container = self
            .box_model
            .flexbox
            .as_ref()
            .and_then(|flexbox| flexbox.get("containerNodeActorID"))
            .and_then(Value::as_str)
            .map(ActorId::from)
            .or_else(|| (*self.selected).clone());
        let Some(container) = container else {
            return;
        };
        if let Some(highlighter) = self.page_highlighters.get("flex").cloned() {
            match on {
                true => live.run(
                    highlighter.show(Some(&container), json!({ "color": "#9400FF" })),
                    |_, ()| {},
                ),
                false => live.run(highlighter.hide(), |_, ()| {}),
            }
            return;
        }
        let Some(inspector) = self.inspector.clone() else {
            return;
        };
        live.run(
            inspector.highlighter(HighlighterKind::Flexbox),
            move |toolbox: &mut Toolbox, highlighter: Option<Highlighter>| {
                let (Some(highlighter), Some(live)) = (highlighter, toolbox.live().cloned()) else {
                    return;
                };
                live.run(
                    highlighter.show(Some(&container), json!({ "color": "#9400FF" })),
                    |_, ()| {},
                );
                toolbox
                    .inspector
                    .page_highlighters
                    .insert("flex", highlighter);
            },
        );
    }

    pub(crate) fn screenshot_node(
        &mut self,
        node: &ActorId,
    ) -> browser_devtools::ScreenshotRequest {
        browser_devtools::ScreenshotRequest {
            node: Some(node.clone()),
            ..browser_devtools::ScreenshotRequest::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EditRequest {
    Attributes(ActorId),
    Text(ActorId),
    Html(ActorId),
    Insert(ActorId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Copy {
    OuterHtml,
    InnerHtml,
    Selector,
    CssPath,
    XPath,
}

fn sort_property(name: &str) -> (bool, String) {
    (name.starts_with('-'), name.to_owned())
}

pub(crate) fn parse_attributes(text: &str) -> Vec<(String, String)> {
    let mut attributes = Vec::new();
    let mut chars = text.chars().peekable();
    loop {
        while chars
            .peek()
            .is_some_and(|character| character.is_whitespace())
        {
            chars.next();
        }
        let mut name = String::new();
        while let Some(&character) = chars.peek() {
            if character.is_whitespace() || character == '=' {
                break;
            }
            name.push(character);
            chars.next();
        }
        if name.is_empty() {
            break;
        }
        while chars
            .peek()
            .is_some_and(|character| character.is_whitespace())
        {
            chars.next();
        }
        let mut value = String::new();
        if chars.peek() == Some(&'=') {
            chars.next();
            while chars
                .peek()
                .is_some_and(|character| character.is_whitespace())
            {
                chars.next();
            }
            match chars.peek().copied() {
                Some(quote @ ('"' | '\'')) => {
                    chars.next();
                    for character in chars.by_ref() {
                        if character == quote {
                            break;
                        }
                        value.push(character);
                    }
                }
                _ => {
                    while let Some(&character) = chars.peek() {
                        if character.is_whitespace() {
                            break;
                        }
                        value.push(character);
                        chars.next();
                    }
                }
            }
        }
        attributes.push((name, value.replace("&quot;", "\"").replace("&amp;", "&")));
    }
    attributes
}
