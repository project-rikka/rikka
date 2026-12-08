use std::sync::Arc;

use browser_devtools::{
    ActorEvent, Field, ResourceChange, ResourceKind, StorageForm, StorageFront, StoreEdit,
    StoreObjects,
};
use rikka_app::prelude::*;
use rikka_ui::hash_of;
use serde_json::{Map, Value};

use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::table::{self, Column};
use crate::widgets::{ROW, code, empty, glyph, heading, tree};

const KINDS: [ResourceKind; 5] = [
    ResourceKind::CacheStorage,
    ResourceKind::Cookies,
    ResourceKind::IndexedDb,
    ResourceKind::LocalStorage,
    ResourceKind::SessionStorage,
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Selection {
    kind: ResourceKind,
    host: String,
    names: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
pub(crate) struct CellEdit {
    row: usize,
    field: String,
    document: TextDocument,
}

impl PartialEq for CellEdit {
    fn eq(&self, other: &CellEdit) -> bool {
        self.row == other.row && self.field == other.field && self.document.same(&other.document)
    }
}

#[derive(State)]
pub(crate) struct StoragePanel {
    #[untracked]
    watching: bool,
    #[untracked]
    filter: TextDocument,
    stores: Tracked<Arc<Vec<StorageForm>>>,
    selected: Tracked<Option<Selection>>,
    fields: Tracked<Arc<Vec<Field>>>,
    rows: Tracked<Arc<Vec<Map<String, Value>>>>,
    total: Tracked<u64>,
    row: Tracked<Option<usize>>,
    edit: Tracked<Option<CellEdit>>,
    collapsed: Tracked<Arc<Vec<String>>>,
    ratio: Tracked<f32>,
}

impl StoragePanel {
    pub(crate) fn new() -> StoragePanel {
        StoragePanel {
            watching: false,
            filter: TextDocument::new(""),
            stores: Tracked::new(Arc::new(Vec::new())),
            selected: Tracked::new(None),
            fields: Tracked::new(Arc::new(Vec::new())),
            rows: Tracked::new(Arc::new(Vec::new())),
            total: Tracked::new(0),
            row: Tracked::new(None),
            edit: Tracked::new(None),
            collapsed: Tracked::new(Arc::new(Vec::new())),
            ratio: Tracked::new(0.22),
        }
    }

    pub(crate) fn attach(&mut self, live: &Live) {
        self.stores.set(Arc::new(Vec::new()));
        self.rows.set(Arc::new(Vec::new()));
        self.selected.set(None);
        if self.watching {
            self.watching = false;
            self.shown(live);
        }
    }

    pub(crate) fn shown(&mut self, live: &Live) {
        if self.watching {
            return;
        }
        self.watching = true;
        live.run(live.base.watcher.watch_resources(&KINDS), |_, ()| {});
    }

    fn store(&self, kind: ResourceKind) -> Option<StorageForm> {
        self.stores.iter().find(|store| store.kind == kind).cloned()
    }

    pub(crate) fn resources(&mut self, live: &Live, change: &ResourceChange) {
        match change {
            ResourceChange::Available(kind, forms) => {
                let stores = Arc::make_mut(&mut self.stores);
                for form in forms
                    .iter()
                    .filter_map(|form| StorageForm::from_resource(*kind, form))
                {
                    stores.retain(|store| store.kind != form.kind);
                    stores.push(form);
                }
                stores.sort_by_key(|store| KINDS.iter().position(|kind| *kind == store.kind));
                if self.selected.is_none()
                    && let Some(first) = self
                        .stores
                        .iter()
                        .find(|store| store.kind == ResourceKind::Cookies)
                    && let Some(host) = first.hosts.keys().next().cloned()
                {
                    self.select(
                        live,
                        Selection {
                            kind: ResourceKind::Cookies,
                            host,
                            names: None,
                        },
                    );
                }
            }
            ResourceChange::Destroyed(kind, _) => {
                Arc::make_mut(&mut self.stores).retain(|store| store.kind != *kind);
            }
            ResourceChange::Updated(..) => {}
        }
    }

    pub(crate) fn event(&mut self, live: &Live, event: &ActorEvent) -> bool {
        let Some(store) = self
            .stores
            .iter()
            .find(|store| store.actor == event.actor)
            .cloned()
        else {
            return false;
        };
        match event.kind.as_str() {
            "storesUpdate" => {
                let data = event.packet.get("data").cloned().unwrap_or_default();
                let stores = Arc::make_mut(&mut self.stores);
                if let Some(found) = stores
                    .iter_mut()
                    .find(|candidate| candidate.actor == store.actor)
                {
                    for (section, adding) in [("added", true), ("deleted", false)] {
                        let Some(kinds) = data.get(section).and_then(Value::as_object) else {
                            continue;
                        };
                        for hosts in kinds.values() {
                            let Some(hosts) = hosts.as_object() else {
                                continue;
                            };
                            for (host, names) in hosts {
                                let names: Vec<String> = names
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .filter_map(|name| name.as_str().map(str::to_owned))
                                    .collect();
                                let entry = found.hosts.entry(host.clone()).or_default();
                                for name in names {
                                    match adding {
                                        true if !entry.contains(&name)
                                            && store.kind == ResourceKind::IndexedDb =>
                                        {
                                            entry.push(name)
                                        }
                                        false => entry.retain(|known| *known != name),
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                }
                if self
                    .selected
                    .as_ref()
                    .is_some_and(|selected| selected.kind == store.kind)
                {
                    self.refresh(live);
                }
                true
            }
            "storesCleared" => {
                if self
                    .selected
                    .as_ref()
                    .is_some_and(|selected| selected.kind == store.kind)
                {
                    self.refresh(live);
                }
                true
            }
            _ => false,
        }
    }

    fn select(&mut self, live: &Live, selection: Selection) {
        self.selected.set(Some(selection));
        self.row.set(None);
        self.edit.set(None);
        self.refresh(live);
    }

    pub(crate) fn refresh(&mut self, live: &Live) {
        let Some(selection) = (*self.selected).clone() else {
            return;
        };
        let Some(store) = self.store(selection.kind) else {
            return;
        };
        let front = StorageFront::new(live.client(), store.actor.clone());
        let sub_type = match (&selection.kind, &selection.names) {
            (ResourceKind::IndexedDb, Some(names)) if names.len() >= 2 => Some("object store"),
            (ResourceKind::IndexedDb, Some(_)) => Some("database"),
            _ => None,
        };
        let names = selection
            .names
            .clone()
            .map(|names| vec![serde_json::to_string(&names).unwrap_or_default()]);
        let objects = front.objects(&selection.host, names, 0);
        let fields = front.fields(sub_type);
        let expected = selection.clone();
        live.run(
            async move { Ok((objects.await?, fields.await.unwrap_or_default())) },
            move |toolbox: &mut Toolbox, (objects, fields): (StoreObjects, Vec<Field>)| {
                let panel = &mut toolbox.storage;
                if panel.selected.as_ref() != Some(&expected) {
                    return;
                }
                panel.total.set(objects.total);
                panel.rows.set(Arc::new(objects.rows));
                panel.fields.set(Arc::new(fields));
            },
        );
    }

    fn front(&self, live: &Live) -> Option<(StorageFront, Selection)> {
        let selection = (*self.selected).clone()?;
        let store = self.store(selection.kind)?;
        Some((StorageFront::new(live.client(), store.actor), selection))
    }

    fn key_of(&self, row: &Map<String, Value>, kind: ResourceKind) -> String {
        let field = match kind {
            ResourceKind::Cookies => "uniqueKey",
            ResourceKind::CacheStorage => "url",
            _ => "name",
        };
        cell_text(row.get(field))
    }

    pub(crate) fn remove_row(&mut self, live: &Live, index: usize) {
        let Some((front, selection)) = self.front(live) else {
            return;
        };
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        let mut name = self.key_of(&row, selection.kind);
        if selection.kind == ResourceKind::IndexedDb
            && let Some(names) = &selection.names
        {
            let mut path = names.clone();
            path.push(name.clone());
            name = serde_json::to_string(&path).unwrap_or(name);
        }
        live.run(
            front.remove(&selection.host, &name),
            |toolbox: &mut Toolbox, ()| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.storage.refresh(&live);
                }
            },
        );
    }

    pub(crate) fn remove_all(&mut self, live: &Live) {
        let Some((front, selection)) = self.front(live) else {
            return;
        };
        let name = selection
            .names
            .as_ref()
            .map(|names| serde_json::to_string(names).unwrap_or_default())
            .unwrap_or_default();
        let request = match selection.kind {
            ResourceKind::Cookies => front.remove_all(&selection.host, None),
            ResourceKind::IndexedDb | ResourceKind::CacheStorage => {
                front.remove_all(&selection.host, Some(&name))
            }
            _ => front.remove_all(&selection.host, None),
        };
        live.run(request, |toolbox: &mut Toolbox, ()| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.storage.refresh(&live);
            }
        });
    }

    pub(crate) fn add_row(&mut self, live: &Live) {
        let Some((front, selection)) = self.front(live) else {
            return;
        };
        let guid = format!(
            "{:x}",
            rikka_ui::hash_of((selection.host.as_str(), self.rows.len(), *self.total))
        );
        live.run(
            front.add(&guid, &selection.host),
            |toolbox: &mut Toolbox, ()| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.storage.refresh(&live);
                }
            },
        );
    }

    pub(crate) fn begin_edit(&mut self, row: usize, field: &str) {
        let Some(values) = self.rows.get(row) else {
            return;
        };
        let editable = self
            .fields
            .iter()
            .any(|candidate| candidate.name == field && candidate.editable);
        if !editable {
            return;
        }
        let document = TextDocument::new(cell_text(values.get(field)));
        document.select_all();
        self.edit.set(Some(CellEdit {
            row,
            field: field.to_owned(),
            document,
        }));
    }

    pub(crate) fn commit_edit(&mut self, live: &Live) {
        let Some(edit) = (*self.edit).clone() else {
            return;
        };
        self.edit.set(None);
        let Some((front, selection)) = self.front(live) else {
            return;
        };
        let Some(mut row) = self.rows.get(edit.row).cloned() else {
            return;
        };
        let old = cell_text(row.get(&edit.field));
        let new = edit.document.text();
        if old == new {
            return;
        }
        for (_, value) in row.iter_mut() {
            if let Some(text) = long_initial(value) {
                *value = Value::String(text);
            }
        }
        row.insert(edit.field.clone(), Value::String(new.clone()));
        let change = StoreEdit {
            host: selection.host,
            field: edit.field,
            old_value: old,
            new_value: new,
            row,
        };
        live.run(front.edit(&change), |toolbox: &mut Toolbox, ()| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.storage.refresh(&live);
            }
        });
    }

    fn toggle_collapsed(&mut self, key: String) {
        let collapsed = Arc::make_mut(&mut self.collapsed);
        match collapsed.iter().position(|known| *known == key) {
            Some(at) => {
                collapsed.remove(at);
            }
            None => collapsed.push(key),
        }
    }
}

fn long_initial(value: &Value) -> Option<String> {
    match value {
        Value::Object(fields)
            if fields.get("type").and_then(Value::as_str) == Some("longString") =>
        {
            fields
                .get("initial")
                .and_then(Value::as_str)
                .map(str::to_owned)
        }
        _ => None,
    }
}

fn cell_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Object(fields)) => fields
            .get("initial")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| Value::Object(fields.clone()).to_string()),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn kind_label(kind: ResourceKind) -> Label {
    match kind {
        ResourceKind::Cookies => tr!("devtools.storage.cookies"),
        ResourceKind::LocalStorage => tr!("devtools.storage.local"),
        ResourceKind::SessionStorage => tr!("devtools.storage.session"),
        ResourceKind::IndexedDb => tr!("devtools.storage.indexed-db"),
        ResourceKind::CacheStorage => tr!("devtools.storage.cache"),
        _ => Label::from(kind.name()),
    }
}

fn field_label(name: &str) -> Label {
    match name {
        "name" => tr!("devtools.storage.name"),
        "value" => tr!("devtools.storage.value"),
        "host" => tr!("devtools.storage.domain"),
        "path" => tr!("devtools.storage.path"),
        "expires" => tr!("devtools.storage.expires"),
        "size" => tr!("devtools.storage.size"),
        other => Label::from(other.to_owned()),
    }
}

#[derive(Clone, Debug)]
enum TreeRow {
    Kind(ResourceKind, bool),
    Host(ResourceKind, String, bool),
    Name(ResourceKind, String, Vec<String>, usize),
}

fn tree_rows(panel: &StoragePanel) -> Vec<TreeRow> {
    let collapsed = Arc::clone(&panel.collapsed);
    let mut rows = Vec::new();
    for store in panel.stores.iter() {
        let kind_key = store.kind.name().to_owned();
        let kind_open = !collapsed.contains(&kind_key);
        rows.push(TreeRow::Kind(store.kind, kind_open));
        if !kind_open {
            continue;
        }
        for (host, names) in &store.hosts {
            let nested = store.kind == ResourceKind::IndexedDb && !names.is_empty();
            let host_key = format!("{kind_key}|{host}");
            let host_open = nested && !collapsed.contains(&host_key);
            rows.push(TreeRow::Host(store.kind, host.clone(), host_open));
            if !host_open {
                continue;
            }
            let mut paths: Vec<Vec<String>> = names
                .iter()
                .map(|name| {
                    serde_json::from_str::<Vec<String>>(name).unwrap_or_else(|_| vec![name.clone()])
                })
                .collect();
            paths.sort();
            for path in paths {
                let depth = (path.len() + 1).min(3);
                rows.push(TreeRow::Name(store.kind, host.clone(), path, depth));
            }
        }
    }
    rows
}

pub(crate) fn view(panel: &StoragePanel) -> Element {
    if panel.stores.is_empty() {
        return empty(MaterialSymbol::DATABASE, tr!("devtools.storage.empty"));
    }
    split(
        Axis::Horizontal,
        *panel.ratio,
        component(|panel: &StoragePanel| panel, store_tree),
        component(|panel: &StoragePanel| panel, store_table),
    )
    .on_resize(|toolbox: &mut Toolbox, ratio: f32| toolbox.storage.ratio.set(ratio))
    .fill()
    .any()
}

fn store_tree(panel: &StoragePanel) -> Element {
    let rows = Arc::new(tree_rows(panel));
    let selected = (*panel.selected).clone();
    let count = rows.len();
    let cells = Arc::clone(&rows);
    let named = Arc::clone(&rows);
    lazy_column(count, move |slot| {
        let row = cells[slot.index].clone();
        let (depth, twisty, label, chosen, press): (
            usize,
            Option<bool>,
            String,
            bool,
            Option<Selection>,
        ) = match &row {
            TreeRow::Kind(kind, open) => {
                (0, Some(*open), kind_label(*kind).to_string(), false, None)
            }
            TreeRow::Host(kind, host, open) => (
                1,
                (*kind == ResourceKind::IndexedDb).then_some(*open),
                host.clone(),
                selected.as_ref().is_some_and(|selected| {
                    selected.kind == *kind && selected.host == *host && selected.names.is_none()
                }),
                Some(Selection {
                    kind: *kind,
                    host: host.clone(),
                    names: None,
                }),
            ),
            TreeRow::Name(kind, host, path, depth) => (
                *depth,
                None,
                path.last().cloned().unwrap_or_default(),
                selected
                    .as_ref()
                    .is_some_and(|selected| selected.names.as_ref() == Some(path)),
                Some(Selection {
                    kind: *kind,
                    host: host.clone(),
                    names: Some(path.clone()),
                }),
            ),
        };
        let toggle_key = match &row {
            TreeRow::Kind(kind, _) => Some(kind.name().to_owned()),
            TreeRow::Host(kind, host, _) => Some(format!("{}|{host}", kind.name())),
            TreeRow::Name(..) => None,
        };
        let content = text(label).caption().no_wrap().color(match chosen {
            true => palette().accent,
            false => palette().text,
        });
        container(tree::row(
            depth,
            twisty.map(|open| tree::twisty(open).any()),
            content.any(),
        ))
        .on_press(move |toolbox: &mut Toolbox| {
            if let Some(selection) = press.clone() {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.storage.select(&live, selection);
                }
            } else if let Some(key) = toggle_key.clone() {
                toolbox.storage.toggle_collapsed(key);
            }
        })
        .height(ROW)
        .fill_width()
        .any()
    })
    .uniform(ROW)
    .named(move |index| match &named[index] {
        TreeRow::Kind(kind, _) => hash_of(kind.name()),
        TreeRow::Host(kind, host, _) => hash_of((kind.name(), host.as_str())),
        TreeRow::Name(kind, host, path, _) => hash_of((kind.name(), host.as_str(), path.join("/"))),
    })
    .padding(Inset::xy(0.0, Space::TIGHT))
    .fill()
    .any()
}

fn store_table(panel: &StoragePanel) -> Element {
    let Some(selection) = (*panel.selected).clone() else {
        return empty(MaterialSymbol::DATABASE, tr!("devtools.storage.choose"));
    };
    let fields: Vec<Field> = panel
        .fields
        .iter()
        .filter(|field| !field.hidden && !field.private)
        .cloned()
        .collect();
    let filter = panel.filter.text().to_lowercase();
    let rows: Vec<(usize, Map<String, Value>)> = panel
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            filter.is_empty()
                || row
                    .values()
                    .any(|value| cell_text(Some(value)).to_lowercase().contains(&filter))
        })
        .map(|(index, row)| (index, row.clone()))
        .collect();
    let portion = 1.0 / fields.len().max(1) as f32;
    let specs: Vec<Column> = fields
        .iter()
        .map(|field| Column::new(field_label(&field.name), portion))
        .collect();
    let selected_row = *panel.row;
    let edit = (*panel.edit).clone();
    let can_add = panel
        .store(selection.kind)
        .is_some_and(|store| store.traits.supports_add_item);
    let bar = crate::widgets::bar(
        [
            Some(
                search_field(&panel.filter)
                    .placeholder(tr!("devtools.storage.filter"))
                    .control_size(ControlSize::Small)
                    .width(200.0)
                    .any(),
            ),
            Some(spacer().grow(1.0).any()),
            can_add.then(|| {
                glyph(MaterialSymbol::ADD)
                    .on_press(|toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.storage.add_row(&live);
                        }
                    })
                    .tooltip(tr!("devtools.storage.add"))
            }),
            Some(
                glyph(MaterialSymbol::REFRESH)
                    .on_press(|toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.storage.refresh(&live);
                        }
                    })
                    .tooltip(tr!("devtools.storage.refresh")),
            ),
            Some(
                glyph(MaterialSymbol::DELETE_SWEEP)
                    .on_press(|toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.storage.remove_all(&live);
                        }
                    })
                    .tooltip(tr!("devtools.storage.remove-all")),
            ),
        ]
        .into_iter()
        .flatten(),
    );
    let header = table::plain_header(&specs);
    let rows = Arc::new(rows);
    let count = rows.len();
    let cells = Arc::clone(&rows);
    let field_names: Arc<Vec<String>> =
        Arc::new(fields.iter().map(|field| field.name.clone()).collect());
    let names = Arc::clone(&field_names);
    let list = lazy_column(count, move |slot| {
        let (index, row) = &cells[slot.index];
        let index = *index;
        let contents = names
            .iter()
            .map(|field| match &edit {
                Some(edit) if edit.row == index && edit.field == *field => {
                    text_field(&edit.document)
                        .control_size(ControlSize::Small)
                        .autofocus(true)
                        .on_submit(|toolbox: &mut Toolbox| {
                            if let Some(live) = toolbox.live().cloned() {
                                toolbox.storage.commit_edit(&live);
                            }
                        })
                        .on_key(|toolbox: &mut Toolbox, key: Key, _: Modifiers| match key {
                            Key::Escape => {
                                toolbox.storage.edit.set(None);
                                true
                            }
                            _ => false,
                        })
                        .fill_width()
                        .any()
                }
                _ => {
                    let field = field.clone();
                    container(code(cell_text(row.get(&field))))
                        .on_press(move |toolbox: &mut Toolbox| {
                            if toolbox.storage.row.as_ref() == Some(&index) {
                                toolbox.storage.begin_edit(index, &field);
                            } else {
                                toolbox.storage.row.set(Some(index));
                            }
                        })
                        .fill_width()
                        .any()
                }
            })
            .collect();
        let line = container(table::cells(&specs, contents))
            .background(match selected_row == Some(index) {
                true => palette().selection.with_alpha(0.3),
                false => Color::rgba(0.0, 0.0, 0.0, 0.0),
            })
            .fill_width();
        context_area(line, move || {
            vec![
                menu_item(tr!("devtools.storage.delete")).on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.storage.remove_row(&live, index);
                    }
                }),
                menu_item(tr!("devtools.storage.remove-all")).on_press(|toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.storage.remove_all(&live);
                    }
                }),
            ]
        })
        .any()
    })
    .uniform(ROW)
    .on_key(
        |toolbox: &mut Toolbox, key: Key, _: Modifiers, _: Option<usize>| match key {
            Key::Delete => {
                if let (Some(live), Some(row)) = (toolbox.live().cloned(), *toolbox.storage.row) {
                    toolbox.storage.remove_row(&live, row);
                }
                true
            }
            _ => false,
        },
    )
    .fill();
    let detail = selected_row
        .and_then(|row| panel.rows.get(row).cloned())
        .map(|row| detail_view(&row, &field_names));
    let table = column_of([bar, header, list.any()]).fill().any();
    match detail {
        Some(detail) => split(Axis::Horizontal, 0.7, table, detail).fill().any(),
        None => table,
    }
}

fn detail_view(row: &Map<String, Value>, fields: &[String]) -> Element {
    let mut lines = vec![heading(tr!("devtools.storage.data"))];
    for field in fields {
        let value = cell_text(row.get(field));
        lines.push(
            code(format!("{field}:"))
                .color(theme().syntax().color(rikka_theme::Token::Property))
                .any(),
        );
        let parsed = serde_json::from_str::<Value>(&value)
            .ok()
            .filter(|parsed| parsed.is_object() || parsed.is_array())
            .and_then(|parsed| serde_json::to_string_pretty(&parsed).ok());
        lines.push(code(parsed.unwrap_or(value)).any());
    }
    scrollable(column_of(lines).gap(2.0).padding(Space::SNUG).fill_width())
        .fill()
        .any()
}
