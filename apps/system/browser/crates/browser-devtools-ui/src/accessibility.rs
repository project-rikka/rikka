use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use browser_devtools::{
    AccessibleDetails, AccessibleForm, AccessibleWalker, ActorEvent, ActorId, ParentAccessibility,
    Simulation, Simulator,
};
use rikka_app::prelude::*;
use rikka_ui::hash_of;
use serde_json::Value;

use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::{ROW, code, empty, glyph, heading, toggle, tree};

#[derive(Clone, Debug, PartialEq)]
struct Row {
    actor: ActorId,
    depth: usize,
    form: AccessibleForm,
    expanded: bool,
}

#[derive(State)]
pub(crate) struct AccessibilityPanel {
    #[untracked]
    parent: Option<ParentAccessibility>,
    #[untracked]
    walker: Option<AccessibleWalker>,
    #[untracked]
    simulator: Option<Simulator>,
    enabled: Tracked<bool>,
    forms: Tracked<Arc<HashMap<ActorId, AccessibleForm>>>,
    children: Tracked<Arc<HashMap<Option<ActorId>, Vec<ActorId>>>>,
    expanded: Tracked<Arc<HashSet<ActorId>>>,
    selected: Tracked<Option<ActorId>>,
    details: Tracked<Option<(ActorId, Arc<AccessibleDetails>)>>,
    simulation: Tracked<Simulation>,
    picking: Tracked<bool>,
    tabbing: Tracked<bool>,
    ratio: Tracked<f32>,
}

impl AccessibilityPanel {
    pub(crate) fn new() -> AccessibilityPanel {
        AccessibilityPanel {
            parent: None,
            walker: None,
            simulator: None,
            enabled: Tracked::new(false),
            forms: Tracked::new(Arc::new(HashMap::new())),
            children: Tracked::new(Arc::new(HashMap::new())),
            expanded: Tracked::new(Arc::new(HashSet::new())),
            selected: Tracked::new(None),
            details: Tracked::new(None),
            simulation: Tracked::new(Simulation::None),
            picking: Tracked::new(false),
            tabbing: Tracked::new(false),
            ratio: Tracked::new(0.6),
        }
    }

    pub(crate) fn attach(&mut self, live: &Live) {
        self.parent = live
            .base
            .globals
            .parent_accessibility_actor
            .clone()
            .map(|actor| ParentAccessibility::new(live.client(), actor));
        self.walker = None;
        self.forms.set(Arc::new(HashMap::new()));
        self.children.set(Arc::new(HashMap::new()));
        self.selected.set(None);
        if *self.enabled {
            self.load_walker(live);
        }
    }

    pub(crate) fn detach(&mut self, live: &Live) {
        if let Some(walker) = &self.walker {
            live.run(walker.unhighlight(), |_, ()| {});
        }
    }

    pub(crate) fn shown(&mut self, live: &Live) {
        let Some(parent) = self.parent.clone() else {
            return;
        };
        live.run(parent.bootstrap(), |toolbox: &mut Toolbox, state: Value| {
            let enabled = state
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            toolbox.accessibility.enabled.set(enabled);
            if enabled && let Some(live) = toolbox.live().cloned() {
                toolbox.accessibility.load_walker(&live);
            }
        });
    }

    fn enable(&mut self, live: &Live, enable: bool) {
        let Some(parent) = self.parent.clone() else {
            return;
        };
        let request = match enable {
            true => crate::live::boxed(parent.enable()),
            false => crate::live::boxed(parent.disable()),
        };
        live.run(request, move |toolbox: &mut Toolbox, ()| {
            toolbox.accessibility.enabled.set(enable);
            let Some(live) = toolbox.live().cloned() else {
                return;
            };
            match enable {
                true => toolbox.accessibility.load_walker(&live),
                false => {
                    toolbox.accessibility.walker = None;
                    toolbox.accessibility.forms.set(Arc::new(HashMap::new()));
                    toolbox.accessibility.children.set(Arc::new(HashMap::new()));
                }
            }
        });
    }

    fn load_walker(&mut self, live: &Live) {
        let Some(accessibility) = live.accessibility() else {
            return;
        };
        let walker = accessibility.walker();
        let simulator = accessibility.simulator();
        live.run(
            async move {
                accessibility.bootstrap().await?;
                let walker = walker.await?;
                let simulator = simulator.await.ok().flatten();
                let children = walker.children().await?;
                Ok((walker, simulator, children))
            },
            |toolbox: &mut Toolbox,
             (walker, simulator, children): (
                AccessibleWalker,
                Option<Simulator>,
                Vec<AccessibleForm>,
            )| {
                let panel = &mut toolbox.accessibility;
                panel.walker = Some(walker);
                panel.simulator = simulator;
                panel.store_children(None, children);
            },
        );
    }

    fn store_children(&mut self, parent: Option<ActorId>, children: Vec<AccessibleForm>) {
        let forms = Arc::make_mut(&mut self.forms);
        let ids: Vec<ActorId> = children.iter().map(|form| form.actor.clone()).collect();
        for form in children {
            forms.insert(form.actor.clone(), form);
        }
        Arc::make_mut(&mut self.children).insert(parent, ids);
    }

    fn toggle(&mut self, live: &Live, actor: &ActorId) {
        let expanded = Arc::make_mut(&mut self.expanded);
        if !expanded.remove(actor) {
            expanded.insert(actor.clone());
            if !self.children.contains_key(&Some(actor.clone()))
                && let Some(walker) = &self.walker
            {
                let parent = actor.clone();
                live.run(
                    walker.accessible(actor).children(),
                    move |toolbox: &mut Toolbox, children: Vec<AccessibleForm>| {
                        toolbox
                            .accessibility
                            .store_children(Some(parent.clone()), children);
                    },
                );
            }
        }
    }

    fn select(&mut self, live: &Live, actor: &ActorId) {
        self.selected.set(Some(actor.clone()));
        let Some(walker) = &self.walker else {
            return;
        };
        let accessible = walker.accessible(actor);
        let target = actor.clone();
        live.run(walker.highlight(actor), |_, ()| {});
        live.run(
            accessible.details(),
            move |toolbox: &mut Toolbox, details: AccessibleDetails| {
                toolbox
                    .accessibility
                    .details
                    .set(Some((target.clone(), Arc::new(details))));
            },
        );
    }

    fn simulate(&mut self, live: &Live, simulation: Simulation) {
        self.simulation.set(simulation);
        if let Some(simulator) = &self.simulator {
            live.run(simulator.simulate(simulation), |_, _| {});
        }
    }

    fn pick(&mut self, live: &Live) {
        let Some(walker) = &self.walker else {
            return;
        };
        let picking = !*self.picking;
        self.picking.set(picking);
        let request = match picking {
            true => crate::live::boxed(walker.pick()),
            false => crate::live::boxed(walker.cancel_pick()),
        };
        live.run(request, |_, ()| {});
    }

    fn tabbing_order(&mut self, live: &Live, root: Option<ActorId>) {
        let Some(walker) = &self.walker else {
            return;
        };
        let on = !*self.tabbing;
        self.tabbing.set(on);
        match (on, root) {
            (true, Some(root)) => live.run(walker.show_tabbing_order(&root), |_, _| {}),
            _ => live.run(walker.hide_tabbing_order(), |_, ()| {}),
        }
    }

    pub(crate) fn event(&mut self, live: &Live, event: &ActorEvent) -> bool {
        let Some(walker) = &self.walker else {
            return false;
        };
        if *walker.actor() != event.actor {
            return false;
        }
        match event.kind.as_str() {
            "pickerAccessiblePicked" | "pickerAccessibleHovered" | "pickerAccessiblePreviewed" => {
                let picked = event
                    .packet
                    .get("accessible")
                    .and_then(|form| serde_json::from_value::<AccessibleForm>(form.clone()).ok());
                if let Some(form) = picked {
                    let actor = form.actor.clone();
                    Arc::make_mut(&mut self.forms).insert(actor.clone(), form);
                    self.select(live, &actor);
                }
                if event.kind == "pickerAccessiblePicked" {
                    self.picking.set(false);
                }
            }
            "pickerAccessibleCanceled" => self.picking.set(false),
            "documentReady" => self.load_walker(live),
            _ => {}
        }
        true
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        self.flatten(None, 0, &mut rows);
        rows
    }

    fn flatten(&self, parent: Option<ActorId>, depth: usize, rows: &mut Vec<Row>) {
        let Some(children) = self.children.get(&parent) else {
            return;
        };
        for child in children {
            let Some(form) = self.forms.get(child) else {
                continue;
            };
            let expanded = self.expanded.contains(child);
            rows.push(Row {
                actor: child.clone(),
                depth,
                form: form.clone(),
                expanded,
            });
            if expanded {
                self.flatten(Some(child.clone()), depth + 1, rows);
            }
        }
    }
}

fn simulation_label(simulation: Simulation) -> Label {
    match simulation {
        Simulation::None => tr!("devtools.accessibility.no-simulation"),
        Simulation::Achromatopsia => tr!("devtools.accessibility.achromatopsia"),
        Simulation::Protanopia => tr!("devtools.accessibility.protanopia"),
        Simulation::Deuteranopia => tr!("devtools.accessibility.deuteranopia"),
        Simulation::Tritanopia => tr!("devtools.accessibility.tritanopia"),
        Simulation::ContrastLoss => tr!("devtools.accessibility.contrast-loss"),
    }
}

pub(crate) fn view(panel: &AccessibilityPanel) -> Element {
    if !*panel.enabled {
        return status_page(
            MaterialSymbol::ACCESSIBILITY_NEW,
            tr!("devtools.accessibility.disabled"),
        )
        .action(
            button(text(tr!("devtools.accessibility.enable")))
                .primary()
                .on_press(|toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.accessibility.enable(&live, true);
                    }
                }),
        )
        .any();
    }
    let simulation = *panel.simulation;
    let bar = crate::widgets::bar([
        toggle(MaterialSymbol::ARROW_SELECTOR_TOOL, *panel.picking)
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.accessibility.pick(&live);
                }
            })
            .tooltip(tr!("devtools.accessibility.pick")),
        button(text(tr!("devtools.accessibility.turn-off")).caption())
            .ghost()
            .small()
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.accessibility.enable(&live, false);
                }
            })
            .any(),
        combo(
            Simulation::ALL
                .iter()
                .position(|candidate| *candidate == simulation),
        )
        .options(Simulation::ALL.map(simulation_label))
        .control_size(ControlSize::Small)
        .on_select(|toolbox: &mut Toolbox, index: usize| {
            if let (Some(live), Some(simulation)) =
                (toolbox.live().cloned(), Simulation::ALL.get(index))
            {
                toolbox.accessibility.simulate(&live, *simulation);
            }
        })
        .width(200.0)
        .any(),
        row_of([
            checkbox(*panel.tabbing)
                .on_toggle(|toolbox: &mut Toolbox, _: bool| {
                    let Some(live) = toolbox.live().cloned() else {
                        return;
                    };
                    let root = toolbox.inspector.document_element();
                    toolbox.accessibility.tabbing_order(&live, root);
                })
                .any(),
            text(tr!("devtools.accessibility.tabbing"))
                .caption()
                .no_wrap()
                .any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
        spacer().grow(1.0).any(),
        glyph(MaterialSymbol::REFRESH)
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.accessibility.load_walker(&live);
                }
            })
            .tooltip(tr!("devtools.accessibility.refresh")),
    ]);
    let rows = Arc::new(panel.rows());
    let selected = (*panel.selected).clone();
    let count = rows.len();
    let cells = Arc::clone(&rows);
    let named = Arc::clone(&rows);
    let list = lazy_column(count, move |slot| {
        let row = &cells[slot.index];
        let actor = row.actor.clone();
        let toggled = row.actor.clone();
        let issues = row.form.checks.as_ref().is_some_and(|checks| {
            checks
                .as_object()
                .is_some_and(|checks| checks.values().any(|check| !check.is_null()))
        });
        let chosen = selected.as_ref() == Some(&row.actor);
        let twisty = (row.form.child_count > 0).then(|| {
            tree::twisty(row.expanded)
                .on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.accessibility.toggle(&live, &toggled);
                    }
                })
                .any()
        });
        let name = row.form.name.clone().unwrap_or_default();
        container(tree::row(
            row.depth,
            twisty,
            row_of(
                [
                    Some(
                        code(row.form.role.clone())
                            .color(theme().syntax().color(rikka_theme::Token::Tag))
                            .any(),
                    ),
                    Some(
                        code(format!("\"{name}\""))
                            .color(theme().syntax().color(rikka_theme::Token::String))
                            .min_width(0.0)
                            .any(),
                    ),
                    issues.then(|| {
                        icon(MaterialSymbol::WARNING)
                            .extent(Length::px(12.0))
                            .color(palette().warning)
                            .any()
                    }),
                ]
                .into_iter()
                .flatten(),
            )
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .any(),
        ))
        .background(match chosen {
            true => palette().selection.with_alpha(0.3),
            false => Color::rgba(0.0, 0.0, 0.0, 0.0),
        })
        .on_press(move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.accessibility.select(&live, &actor);
            }
        })
        .height(ROW)
        .fill_width()
        .any()
    })
    .uniform(ROW)
    .named(move |index| hash_of(named[index].actor.as_str()))
    .fill();
    let tree = column_of([
        container(
            row_of([
                text(tr!("devtools.accessibility.role"))
                    .caption()
                    .semibold()
                    .muted()
                    .width(Length::portion(0.4))
                    .any(),
                text(tr!("devtools.accessibility.name"))
                    .caption()
                    .semibold()
                    .muted()
                    .any(),
            ])
            .fill_width(),
        )
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .background(palette().surface)
        .fill_width()
        .any(),
        list.any(),
    ])
    .fill()
    .any();
    let side = component(|panel: &AccessibilityPanel| panel, properties);
    column_of([
        bar,
        split(Axis::Horizontal, *panel.ratio, tree, side)
            .on_resize(|toolbox: &mut Toolbox, ratio: f32| toolbox.accessibility.ratio.set(ratio))
            .fill()
            .any(),
    ])
    .fill()
    .any()
}

fn properties(panel: &AccessibilityPanel) -> Element {
    let Some(selected) = (*panel.selected).clone() else {
        return empty(
            MaterialSymbol::ACCESSIBILITY_NEW,
            tr!("devtools.accessibility.choose"),
        );
    };
    let Some(form) = panel.forms.get(&selected).cloned() else {
        return spacer().any();
    };
    let mut lines = vec![heading(tr!("devtools.accessibility.properties"))];
    let pair = |name: &str, value: String| {
        row_of([
            code(format!("{name}:"))
                .color(theme().syntax().color(rikka_theme::Token::Property))
                .width(Length::portion(0.35))
                .any(),
            code(value).grow(1.0).min_width(0.0).any(),
        ])
        .fill_width()
        .any()
    };
    lines.push(pair("role", form.role.clone()));
    lines.push(pair("name", form.name.clone().unwrap_or_default()));
    if let Some(level) = form.level {
        lines.push(pair("level", level.to_string()));
    }
    lines.push(pair("childCount", form.child_count.to_string()));
    if let Some((actor, details)) = panel.details.as_ref()
        && *actor == selected
    {
        if let Some(value) = &details.value {
            lines.push(pair("value", value.clone()));
        }
        if let Some(description) = &details.description {
            lines.push(pair("description", description.clone()));
        }
        if let Some(shortcut) = &details.keyboard_shortcut {
            lines.push(pair("keyboardShortcut", shortcut.clone()));
        }
        if let Some(index) = details.index_in_parent {
            lines.push(pair("indexInParent", index.to_string()));
        }
        lines.push(pair("states", details.states.join(", ")));
        lines.push(pair("actions", details.actions.join(", ")));
        if let Some(attributes) = details.attributes.as_object() {
            lines.push(heading(tr!("devtools.accessibility.attributes")));
            for (name, value) in attributes {
                lines.push(pair(
                    name,
                    match value {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    },
                ));
            }
        }
    }
    if let Some(checks) = form.checks.as_ref().and_then(Value::as_object) {
        let issues: Vec<(&String, &Value)> = checks
            .iter()
            .filter(|(_, check)| !check.is_null())
            .collect();
        if !issues.is_empty() {
            lines.push(heading(tr!("devtools.accessibility.checks")));
            for (name, check) in issues {
                let score = check
                    .get("score")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let issue = check
                    .get("issue")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                lines.push(
                    row_of([
                        icon(MaterialSymbol::WARNING)
                            .extent(Length::px(12.0))
                            .color(palette().warning)
                            .any(),
                        code(format!("{name}: {issue} ({score})")).any(),
                    ])
                    .gap(Space::TIGHT)
                    .align_items(Align::Center)
                    .any(),
                );
            }
        }
    }
    scrollable(column_of(lines).gap(2.0).padding(Space::SNUG).fill_width())
        .fill()
        .any()
}
