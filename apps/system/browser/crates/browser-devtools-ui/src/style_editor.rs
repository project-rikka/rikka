use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use browser_devtools::{ResourceChange, StyleSheetForm, StyleSheets};
use rikka_app::prelude::*;
use rikka_dialog::Filter;
use rikka_ui::hash_of;
use serde_json::Value;

use crate::dock::{Dock, ToolboxKey};
use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::{ROW, code, empty, glyph, layered};

const UPDATE: &str = "rikka-browser-devtools-style-update";
const UPDATE_PAUSE: Duration = Duration::from_millis(300);

#[derive(State)]
pub(crate) struct StyleEditorPanel {
    #[untracked]
    key: Option<ToolboxKey>,
    #[untracked]
    front: Option<StyleSheets>,
    #[untracked]
    documents: HashMap<String, TextDocument>,
    #[untracked]
    filter: TextDocument,
    #[untracked]
    pending_line: Option<(String, u32)>,
    documents_revision: Revision,
    sheets: Tracked<Arc<Vec<StyleSheetForm>>>,
    selected: Tracked<Option<String>>,
    ratio: Tracked<f32>,
}

impl StyleEditorPanel {
    pub(crate) fn new() -> StyleEditorPanel {
        StyleEditorPanel {
            key: None,
            front: None,
            documents: HashMap::new(),
            filter: TextDocument::new(""),
            pending_line: None,
            documents_revision: Revision::new(),
            sheets: Tracked::new(Arc::new(Vec::new())),
            selected: Tracked::new(None),
            ratio: Tracked::new(0.25),
        }
    }

    pub(crate) fn attach(&mut self, live: &Live) {
        self.key = Some(live.key);
        self.front = live.style_sheets();
        self.documents.clear();
        self.documents_revision.changed();
        self.sheets.set(Arc::new(Vec::new()));
        self.selected.set(None);
    }

    pub(crate) fn shown(&mut self, live: &Live) {
        if self.selected.is_none()
            && let Some(first) = self
                .sheets
                .iter()
                .find(|sheet| !sheet.system)
                .map(|sheet| sheet.resource_id.clone())
        {
            self.select(live, &first);
        }
    }

    pub(crate) fn resources(&mut self, live: &Live, change: &ResourceChange) {
        match change {
            ResourceChange::Available(_, sheets) => {
                let list = Arc::make_mut(&mut self.sheets);
                let mut added = None;
                for sheet in sheets.iter().filter_map(StyleSheetForm::from_resource) {
                    list.retain(|known| known.resource_id != sheet.resource_id);
                    if sheet.is_new {
                        added = Some(sheet.resource_id.clone());
                    }
                    list.push(sheet);
                }
                list.sort_by_key(|sheet| sheet.style_sheet_index);
                if let Some(added) = added {
                    self.select(live, &added);
                }
                if let Some((resource, line)) = self.pending_line.clone()
                    && self
                        .sheets
                        .iter()
                        .any(|sheet| sheet.resource_id == resource)
                {
                    self.pending_line = None;
                    self.reveal(live, &resource, line);
                }
            }
            ResourceChange::Updated(_, updates) => {
                let list = Arc::make_mut(&mut self.sheets);
                for update in updates {
                    if let Some(sheet) = list
                        .iter_mut()
                        .find(|sheet| sheet.resource_id == update.resource_id)
                    {
                        if let Some(disabled) =
                            update.updates.get("disabled").and_then(Value::as_bool)
                        {
                            sheet.disabled = disabled;
                        }
                        if let Some(count) = update.updates.get("ruleCount").and_then(Value::as_u64)
                        {
                            sheet.rule_count = count as u32;
                        }
                        if let Some(rules) = update
                            .nested
                            .as_ref()
                            .and_then(|nested| nested.get("atRules"))
                            .and_then(|rules| serde_json::from_value(rules.clone()).ok())
                        {
                            sheet.at_rules = rules;
                        }
                    }
                }
            }
            ResourceChange::Destroyed(_, ids) => {
                let removed: Vec<String> = ids
                    .iter()
                    .filter_map(|id| id.as_str().map(str::to_owned))
                    .collect();
                Arc::make_mut(&mut self.sheets)
                    .retain(|sheet| !removed.contains(&sheet.resource_id));
                if self
                    .selected
                    .as_ref()
                    .is_some_and(|selected| removed.contains(selected))
                {
                    self.selected.set(None);
                }
            }
        }
    }

    pub(crate) fn select(&mut self, live: &Live, resource: &str) {
        self.selected.set(Some(resource.to_owned()));
        if self.documents.contains_key(resource) {
            return;
        }
        let Some(front) = self.front.clone() else {
            return;
        };
        let resource = resource.to_owned();
        live.run(
            front.text(&resource),
            move |toolbox: &mut Toolbox, text: String| {
                let editor = &mut toolbox.style_editor;
                editor
                    .documents
                    .insert(resource.clone(), TextDocument::new(&text));
                editor.documents_revision.changed();
                if let Some((pending, line)) = editor.pending_line.clone()
                    && pending == resource
                {
                    editor.pending_line = None;
                    editor.place(&resource, line);
                }
            },
        );
    }

    fn place(&mut self, resource: &str, line: u32) {
        let Some(document) = self.documents.get(resource) else {
            return;
        };
        let index = (line as usize)
            .saturating_sub(1)
            .min(document.line_count().saturating_sub(1));
        let offset = document.content().line_start(index);
        document.select(offset, offset);
        document.reveal_caret();
    }

    pub(crate) fn reveal(&mut self, live: &Live, resource: &str, line: u32) {
        if !self
            .sheets
            .iter()
            .any(|sheet| sheet.resource_id == resource)
        {
            self.pending_line = Some((resource.to_owned(), line));
            return;
        }
        self.select(live, resource);
        match self.documents.contains_key(resource) {
            true => self.place(resource, line),
            false => self.pending_line = Some((resource.to_owned(), line)),
        }
    }

    fn edited(&mut self) {
        let (Some(resource), Some(key)) = ((*self.selected).clone(), self.key) else {
            return;
        };
        after_keyed(
            (UPDATE, resource.clone()),
            UPDATE_PAUSE,
            move |dock: &mut Dock| {
                let Some(toolbox) = dock.toolbox_mut(key) else {
                    return;
                };
                let editor = &toolbox.style_editor;
                let (Some(front), Some(document)) =
                    (editor.front.clone(), editor.documents.get(&resource))
                else {
                    return;
                };
                let text = document.text();
                crate::live::run(key, front.update(&resource, &text, true), |_, ()| {});
            },
        );
    }

    fn toggle_disabled(&mut self, live: &Live, resource: &str) {
        let Some(front) = self.front.clone() else {
            return;
        };
        let target = resource.to_owned();
        live.run(
            front.toggle_disabled(resource),
            move |toolbox: &mut Toolbox, disabled: bool| {
                let sheets = Arc::make_mut(&mut toolbox.style_editor.sheets);
                if let Some(sheet) = sheets.iter_mut().find(|sheet| sheet.resource_id == target) {
                    sheet.disabled = disabled;
                }
            },
        );
    }

    fn create(&mut self, live: &Live) {
        if let Some(front) = self.front.clone() {
            live.run(front.add("", None), |_, ()| {});
        }
    }

    fn import(&mut self) {
        let Some(key) = self.key else {
            return;
        };
        let title = tr!("devtools.style-editor.import").to_string();
        let parent = window_identifier();
        spawn_blocking(
            move || {
                let path =
                    crate::save::pick_file(title, parent, Filter::named("CSS").pattern("*.css"))?;
                match std::fs::read_to_string(&path) {
                    Ok(text) => Some((text, path)),
                    Err(error) => {
                        tracing::warn!(%error, path = %path.display(), "failed to read style sheet");
                        None
                    }
                }
            },
            move |dock: &mut Dock, chosen: Option<(String, std::path::PathBuf)>| {
                let (Some(toolbox), Some((text, path))) = (dock.toolbox_mut(key), chosen) else {
                    return;
                };
                let Some(front) = toolbox.style_editor.front.clone() else {
                    return;
                };
                let name = path.to_string_lossy().into_owned();
                crate::live::run(key, front.add(&text, Some(&name)), |_, ()| {});
            },
        );
    }

    fn save(&mut self, resource: &str) {
        let Some(document) = self.documents.get(resource) else {
            return;
        };
        let text = document.text();
        let name = self
            .sheets
            .iter()
            .find(|sheet| sheet.resource_id == resource)
            .map(|sheet| sheet.label(tr!("devtools.rules.inline-sheet").as_ref()))
            .unwrap_or_else(|| "style.css".to_owned());
        let name = match name.ends_with(".css") {
            true => name,
            false => format!("{name}.css"),
        };
        crate::save::save_text(text, name);
    }
}

pub(crate) fn view(panel: &StyleEditorPanel) -> Element {
    let sheets = Arc::clone(&panel.sheets);
    if sheets.is_empty() {
        return empty(MaterialSymbol::PALETTE, tr!("devtools.style-editor.empty"));
    }
    let list = component(|panel: &StyleEditorPanel| panel, sheet_list);
    let editor = component(|panel: &StyleEditorPanel| panel, editor_view);
    split(Axis::Horizontal, *panel.ratio, list, editor)
        .on_resize(|toolbox: &mut Toolbox, ratio: f32| toolbox.style_editor.ratio.set(ratio))
        .fill()
        .any()
}

fn sheet_list(panel: &StyleEditorPanel) -> Element {
    let filter = panel.filter.text().to_lowercase();
    let inline = tr!("devtools.rules.inline-sheet").to_string();
    let sheets: Arc<Vec<StyleSheetForm>> = Arc::new(
        panel
            .sheets
            .iter()
            .filter(|sheet| !sheet.system)
            .filter(|sheet| {
                filter.is_empty() || sheet.label(&inline).to_lowercase().contains(&filter)
            })
            .cloned()
            .collect(),
    );
    let selected = (*panel.selected).clone();
    let at = selected.as_ref().and_then(|selected| {
        sheets
            .iter()
            .position(|sheet| sheet.resource_id == *selected)
    });
    let count = sheets.len();
    let cells = Arc::clone(&sheets);
    let chosen = Arc::clone(&sheets);
    let named = Arc::clone(&sheets);
    let list = lazy_column(count, move |slot| {
        let sheet = &cells[slot.index];
        let resource = sheet.resource_id.clone();
        let label = sheet.label(&inline);
        container(
            row_of([
                glyph(match sheet.disabled {
                    true => MaterialSymbol::VISIBILITY_OFF,
                    false => MaterialSymbol::VISIBILITY,
                })
                .on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.style_editor.toggle_disabled(&live, &resource);
                    }
                })
                .tooltip(tr!("devtools.style-editor.toggle")),
                column_of([
                    text(label).label().no_wrap().any(),
                    text(tr!(
                        "devtools.style-editor.rules",
                        count = i64::from(sheet.rule_count)
                    ))
                    .caption()
                    .muted()
                    .no_wrap()
                    .any(),
                ])
                .min_width(0.0)
                .grow(1.0)
                .any(),
            ])
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .padding(Inset::xy(Space::TIGHT, 2.0))
        .height(ROW * 2.0)
        .fill_width()
        .any()
    })
    .uniform(ROW * 2.0)
    .selected(at)
    .lit(true)
    .named(move |index| hash_of(named[index].resource_id.as_str()))
    .on_select(move |toolbox: &mut Toolbox, index: usize| {
        let Some(sheet) = chosen.get(index) else {
            return;
        };
        if let Some(live) = toolbox.live().cloned() {
            toolbox.style_editor.select(&live, &sheet.resource_id);
        }
    })
    .fill();
    column_of([
        crate::widgets::bar([
            glyph(MaterialSymbol::ADD)
                .on_press(|toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.style_editor.create(&live);
                    }
                })
                .tooltip(tr!("devtools.style-editor.new")),
            glyph(MaterialSymbol::FILE_OPEN)
                .on_press(|toolbox: &mut Toolbox| toolbox.style_editor.import())
                .tooltip(tr!("devtools.style-editor.import")),
            search_field(&panel.filter)
                .placeholder(tr!("devtools.style-editor.filter"))
                .control_size(ControlSize::Small)
                .grow(1.0)
                .min_width(0.0)
                .any(),
        ]),
        list.any(),
    ])
    .fill()
    .any()
}

fn editor_view(panel: &StyleEditorPanel) -> Element {
    panel.documents_revision.read();
    let Some(resource) = (*panel.selected).clone() else {
        return empty(MaterialSymbol::PALETTE, tr!("devtools.style-editor.choose"));
    };
    let Some(document) = panel.documents.get(&resource).cloned() else {
        return container(spinner().extent(Length::px(18.0)))
            .center()
            .fill()
            .any();
    };
    let sheet = panel
        .sheets
        .iter()
        .find(|sheet| sheet.resource_id == resource)
        .cloned();
    let saved = resource.clone();
    let header = crate::widgets::bar([
        text(
            sheet
                .as_ref()
                .map(|sheet| {
                    sheet
                        .href
                        .clone()
                        .unwrap_or_else(|| sheet.label(tr!("devtools.rules.inline-sheet").as_ref()))
                })
                .unwrap_or_default(),
        )
        .caption()
        .muted()
        .no_wrap()
        .grow(1.0)
        .min_width(0.0)
        .any(),
        glyph(MaterialSymbol::SAVE)
            .on_press(move |toolbox: &mut Toolbox| toolbox.style_editor.save(&saved))
            .tooltip(tr!("devtools.style-editor.save")),
    ]);
    let editor = text_editor(&document)
        .code(true)
        .language(rikka_syntax::Language::named("css"))
        .on_change(|toolbox: &mut Toolbox| toolbox.style_editor.edited())
        .fill()
        .any();
    let at_rules = sheet.map(|sheet| sheet.at_rules).unwrap_or_default();
    let body = match at_rules.is_empty() {
        true => editor,
        false => {
            let rules = at_rules.into_iter().map(|rule| {
                let line = rule.line.unwrap_or(1);
                let resource = resource.clone();
                let label = format!(
                    "@{} {}",
                    rule.kind,
                    rule.condition_text
                        .or(rule.layer_name)
                        .or(rule.support_text)
                        .or(rule.container_name)
                        .unwrap_or_default()
                );
                container(
                    row_of([
                        code(label)
                            .color(match rule.matches {
                                Some(false) => palette().text_muted,
                                _ => palette().text,
                            })
                            .grow(1.0)
                            .min_width(0.0)
                            .any(),
                        text(format!(":{line}")).caption().muted().any(),
                    ])
                    .align_items(Align::Center),
                )
                .padding(Inset::xy(Space::SNUG, 2.0))
                .on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.style_editor.reveal(&live, &resource, line);
                    }
                })
                .fill_width()
                .any()
            });
            split(
                Axis::Horizontal,
                0.75,
                editor,
                scrollable(
                    column_of(
                        std::iter::once(crate::widgets::heading(tr!(
                            "devtools.style-editor.at-rules"
                        )))
                        .chain(rules),
                    )
                    .fill_width(),
                )
                .fill(),
            )
            .fill()
            .any()
        }
    };
    layered(column_of([header, body]).fill().any(), Vec::new())
}
