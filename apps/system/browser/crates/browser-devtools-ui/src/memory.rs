use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use browser_devtools::{CensusGrouping, CensusNode, DominatorNode, Tools};
use rikka_app::prelude::*;
use rikka_dialog::Filter;
use rikka_format::format_bytes;
use rikka_ui::hash_of;
use serde_json::Value;

use crate::dock::{Dock, ToolboxKey};
use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::table::{self, Column};
use crate::widgets::{ROW, code, empty, glyph, tree};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Census,
    Dominators,
    Diff,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SnapshotState {
    Saving,
    Reading,
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) index: usize,
    pub(crate) path: Option<String>,
    pub(crate) label: String,
    pub(crate) state: SnapshotState,
    pub(crate) census: Option<Arc<CensusNode>>,
    pub(crate) dominator_tree: Option<u64>,
    pub(crate) dominators: Option<Arc<DominatorNode>>,
}

#[derive(State)]
pub(crate) struct MemoryPanel {
    #[untracked]
    key: Option<ToolboxKey>,
    #[untracked]
    attached: bool,
    #[untracked]
    filter: TextDocument,
    #[untracked]
    taken: usize,
    snapshots: Tracked<Arc<Vec<Snapshot>>>,
    selected: Tracked<Option<usize>>,
    mode: Tracked<Mode>,
    grouping: Tracked<CensusGrouping>,
    expanded: Tracked<Arc<HashSet<u64>>>,
    diff: Tracked<Option<(usize, usize)>>,
    diff_census: Tracked<Option<Arc<CensusNode>>>,
    recording_stacks: Tracked<bool>,
}

impl MemoryPanel {
    pub(crate) fn new() -> MemoryPanel {
        MemoryPanel {
            key: None,
            attached: false,
            filter: TextDocument::new(""),
            taken: 0,
            snapshots: Tracked::new(Arc::new(Vec::new())),
            selected: Tracked::new(None),
            mode: Tracked::new(Mode::Census),
            grouping: Tracked::new(CensusGrouping::CoarseType),
            expanded: Tracked::new(Arc::new(HashSet::new())),
            diff: Tracked::new(None),
            diff_census: Tracked::new(None),
            recording_stacks: Tracked::new(false),
        }
    }

    pub(crate) fn attach(&mut self, live: &Live) {
        self.key = Some(live.key);
        self.attached = false;
    }

    pub(crate) fn shown(&mut self, live: &Live) {
        self.ensure_attached(live);
    }

    fn ensure_attached(&mut self, live: &Live) {
        if self.attached {
            return;
        }
        self.attached = true;
        if let Some(memory) = live.memory() {
            live.run(memory.attach(), |_, ()| {});
        }
    }

    fn update(&mut self, index: usize, change: impl FnOnce(&mut Snapshot)) {
        let snapshots = Arc::make_mut(&mut self.snapshots);
        if let Some(snapshot) = snapshots
            .iter_mut()
            .find(|snapshot| snapshot.index == index)
        {
            change(snapshot);
        }
    }

    fn push(&mut self, label: String, path: Option<String>, state: SnapshotState) -> usize {
        let index = self.taken;
        self.taken += 1;
        Arc::make_mut(&mut self.snapshots).push(Snapshot {
            index,
            path,
            label,
            state,
            census: None,
            dominator_tree: None,
            dominators: None,
        });
        self.selected.set(Some(index));
        index
    }

    pub(crate) fn take(&mut self, live: &Live) {
        self.ensure_attached(live);
        let (Some(memory), Some(tools)) = (live.memory(), live.tools()) else {
            return;
        };
        let label = tr!("devtools.memory.snapshot", number = (self.taken + 1) as i64).to_string();
        let index = self.push(label, None, SnapshotState::Saving);
        live.run(
            async move {
                let id = memory.save_snapshot().await?;
                let path = tools.snapshot_path(&id).await?;
                tools.read_snapshot(&path).await?;
                Ok(path)
            },
            move |toolbox: &mut Toolbox, path: String| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                let panel = &mut toolbox.memory;
                panel.update(index, |snapshot| {
                    snapshot.path = Some(path.clone());
                    snapshot.state = SnapshotState::Reading;
                });
                panel.analyze(&live, index);
            },
        );
    }

    pub(crate) fn import(&mut self) {
        let Some(key) = self.key else {
            return;
        };
        let title = tr!("devtools.memory.import").to_string();
        let parent = window_identifier();
        spawn_blocking(
            move || {
                crate::save::pick_file(
                    title,
                    parent,
                    Filter::named("Firefox snapshot").pattern("*.fxsnapshot"),
                )
            },
            move |dock: &mut Dock, chosen: Option<PathBuf>| {
                let (Some(toolbox), Some(path)) = (dock.toolbox_mut(key), chosen) else {
                    return;
                };
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                let Some(tools) = live.tools() else {
                    return;
                };
                let label = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let path = path.to_string_lossy().into_owned();
                let index = toolbox
                    .memory
                    .push(label, Some(path.clone()), SnapshotState::Reading);
                let read = path.clone();
                live.run(
                    async move { tools.read_snapshot(&read).await },
                    move |toolbox: &mut Toolbox, ()| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.memory.analyze(&live, index);
                        }
                    },
                );
            },
        );
    }

    pub(crate) fn export(&mut self, index: usize) {
        let Some(path) = self
            .snapshots
            .iter()
            .find(|snapshot| snapshot.index == index)
            .and_then(|snapshot| snapshot.path.clone())
        else {
            return;
        };
        crate::save::save_file(
            PathBuf::from(path),
            format!("snapshot-{}.fxsnapshot", index + 1),
        );
    }

    pub(crate) fn delete(&mut self, live: &Live, index: usize) {
        let removed = self
            .snapshots
            .iter()
            .find(|snapshot| snapshot.index == index)
            .cloned();
        Arc::make_mut(&mut self.snapshots).retain(|snapshot| snapshot.index != index);
        if *self.selected == Some(index) {
            self.selected
                .set(self.snapshots.last().map(|snapshot| snapshot.index));
        }
        if let (Some(path), Some(tools)) =
            (removed.and_then(|snapshot| snapshot.path), live.tools())
        {
            live.run(tools.delete_snapshot(&path), |_, ()| {});
        }
    }

    pub(crate) fn select(&mut self, live: &Live, index: usize) {
        self.selected.set(Some(index));
        self.expanded.set(Arc::new(HashSet::new()));
        self.analyze(live, index);
    }

    fn analyze(&mut self, live: &Live, index: usize) {
        let Some(tools) = live.tools() else {
            return;
        };
        let Some(snapshot) = self
            .snapshots
            .iter()
            .find(|snapshot| snapshot.index == index)
            .cloned()
        else {
            return;
        };
        let Some(path) = snapshot.path.clone() else {
            return;
        };
        let filter = self.filter.text();
        match *self.mode {
            Mode::Census | Mode::Diff => {
                let grouping = *self.grouping;
                live.run(
                    tools.census(&path, grouping, &filter),
                    move |toolbox: &mut Toolbox, census: CensusNode| {
                        toolbox.memory.update(index, |snapshot| {
                            snapshot.census = Some(Arc::new(census));
                            snapshot.state = SnapshotState::Ready;
                        });
                    },
                );
                if *self.mode == Mode::Diff {
                    self.compare(live, &tools);
                }
            }
            Mode::Dominators => {
                if snapshot.dominators.is_some() {
                    return;
                }
                let existing = snapshot.dominator_tree;
                let tools_clone = tools.clone();
                live.run(
                    async move {
                        let tree = match existing {
                            Some(tree) => tree,
                            None => tools_clone.compute_dominators(&path).await?,
                        };
                        Ok((tree, tools_clone.dominator_tree(tree).await?))
                    },
                    move |toolbox: &mut Toolbox, (tree, root): (u64, DominatorNode)| {
                        toolbox.memory.update(index, |snapshot| {
                            snapshot.dominator_tree = Some(tree);
                            snapshot.dominators = Some(Arc::new(root));
                            snapshot.state = SnapshotState::Ready;
                        });
                    },
                );
            }
        }
    }

    fn compare(&mut self, live: &Live, tools: &Tools) {
        let Some((first, second)) = *self.diff else {
            return;
        };
        let path = |index: usize| {
            self.snapshots
                .iter()
                .find(|snapshot| snapshot.index == index)
                .and_then(|snapshot| snapshot.path.clone())
        };
        let (Some(first), Some(second)) = (path(first), path(second)) else {
            return;
        };
        let filter = self.filter.text();
        live.run(
            tools.census_diff(&first, &second, *self.grouping, &filter),
            |toolbox: &mut Toolbox, census: CensusNode| {
                toolbox.memory.diff_census.set(Some(Arc::new(census)));
            },
        );
    }

    pub(crate) fn expand_dominator(&mut self, live: &Live, node: u64) {
        let Some(index) = *self.selected else {
            return;
        };
        let Some(snapshot) = self
            .snapshots
            .iter()
            .find(|snapshot| snapshot.index == index)
            .cloned()
        else {
            return;
        };
        let (Some(tree), Some(tools)) = (snapshot.dominator_tree, live.tools()) else {
            return;
        };
        self.toggle(node);
        let loaded = snapshot
            .dominators
            .as_ref()
            .and_then(|root| find_dominator(root, node))
            .is_some_and(|found| {
                found
                    .children
                    .as_ref()
                    .is_some_and(|children| !children.is_empty())
            });
        if loaded {
            return;
        }
        live.run(
            tools.dominated(tree, node, 0),
            move |toolbox: &mut Toolbox, (children, _more): (Vec<DominatorNode>, bool)| {
                toolbox.memory.update(index, |snapshot| {
                    if let Some(root) = snapshot.dominators.as_mut() {
                        let root = Arc::make_mut(root);
                        if let Some(found) = find_dominator_mut(root, node) {
                            found.children = Some(children.clone());
                        }
                    }
                });
            },
        );
    }

    pub(crate) fn toggle(&mut self, id: u64) {
        let expanded = Arc::make_mut(&mut self.expanded);
        if !expanded.remove(&id) {
            expanded.insert(id);
        }
    }

    pub(crate) fn set_mode(&mut self, live: &Live, mode: Mode) {
        self.mode.set(mode);
        self.expanded.set(Arc::new(HashSet::new()));
        if mode == Mode::Diff && self.diff.is_none() {
            let indices: Vec<usize> = self
                .snapshots
                .iter()
                .map(|snapshot| snapshot.index)
                .collect();
            if indices.len() >= 2 {
                self.diff.set(Some((
                    indices[indices.len() - 2],
                    indices[indices.len() - 1],
                )));
            }
        }
        if let Some(index) = *self.selected {
            self.analyze(live, index);
        }
    }

    pub(crate) fn set_grouping(&mut self, live: &Live, grouping: CensusGrouping) {
        self.grouping.set(grouping);
        self.expanded.set(Arc::new(HashSet::new()));
        if let Some(index) = *self.selected {
            self.analyze(live, index);
        }
    }

    pub(crate) fn collect_garbage(&mut self, live: &Live) {
        if let Some(memory) = live.memory() {
            live.run(memory.force_garbage_collection(), |_, ()| {});
        }
    }

    pub(crate) fn toggle_stacks(&mut self, live: &Live) {
        self.ensure_attached(live);
        let Some(memory) = live.memory() else {
            return;
        };
        let on = !*self.recording_stacks;
        self.recording_stacks.set(on);
        let request = match on {
            true => crate::live::boxed(memory.start_allocations()),
            false => crate::live::boxed(memory.stop_allocations()),
        };
        live.run(request, |_, ()| {});
    }
}

fn find_dominator(node: &DominatorNode, id: u64) -> Option<&DominatorNode> {
    if node.node_id == id {
        return Some(node);
    }
    node.children
        .as_ref()?
        .iter()
        .find_map(|child| find_dominator(child, id))
}

fn find_dominator_mut(node: &mut DominatorNode, id: u64) -> Option<&mut DominatorNode> {
    if node.node_id == id {
        return Some(node);
    }
    node.children
        .as_mut()?
        .iter_mut()
        .find_map(|child| find_dominator_mut(child, id))
}

fn frame_name(value: &Value) -> String {
    match value {
        Value::String(name) => name.clone(),
        Value::Object(frame) => {
            let function = frame
                .get("functionDisplayName")
                .and_then(Value::as_str)
                .unwrap_or("(anonymous)");
            let source = frame
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let line = frame
                .get("line")
                .and_then(Value::as_u64)
                .unwrap_or_default();
            format!("{function} — {}:{line}", crate::widgets::short_url(source))
        }
        Value::Null => tr!("devtools.memory.no-stack").to_string(),
        other => other.to_string(),
    }
}

#[derive(Clone, Debug)]
struct CensusRow {
    id: u64,
    depth: usize,
    name: String,
    bytes: i64,
    total_bytes: i64,
    count: i64,
    total_count: i64,
    expandable: bool,
    expanded: bool,
}

fn census_rows(
    node: &CensusNode,
    depth: usize,
    expanded: &HashSet<u64>,
    rows: &mut Vec<CensusRow>,
) {
    let mut children: Vec<&CensusNode> = node.children.iter().flatten().collect();
    children.sort_by_key(|child| std::cmp::Reverse(child.total_bytes.abs()));
    for child in children {
        let open = expanded.contains(&child.id);
        let expandable = child
            .children
            .as_ref()
            .is_some_and(|children| !children.is_empty());
        rows.push(CensusRow {
            id: child.id,
            depth,
            name: frame_name(&child.name),
            bytes: child.bytes,
            total_bytes: child.total_bytes,
            count: child.count,
            total_count: child.total_count,
            expandable,
            expanded: open,
        });
        if open {
            census_rows(child, depth + 1, expanded, rows);
        }
    }
}

#[derive(Clone, Debug)]
struct DominatorRow {
    id: u64,
    depth: usize,
    label: String,
    shallow: u64,
    retained: u64,
    expandable: bool,
    expanded: bool,
}

fn dominator_rows(
    node: &DominatorNode,
    depth: usize,
    expanded: &HashSet<u64>,
    rows: &mut Vec<DominatorRow>,
) {
    let open = depth == 0 || expanded.contains(&node.node_id);
    let label = node
        .label
        .iter()
        .map(frame_name)
        .collect::<Vec<_>>()
        .join(" › ");
    rows.push(DominatorRow {
        id: node.node_id,
        depth,
        label,
        shallow: node.shallow_size,
        retained: node.retained_size,
        expandable: node.more_children_available
            || node
                .children
                .as_ref()
                .is_some_and(|children| !children.is_empty()),
        expanded: open,
    });
    if open && let Some(children) = &node.children {
        for child in children {
            dominator_rows(child, depth + 1, expanded, rows);
        }
    }
}

fn signed(value: i64, diff: bool) -> String {
    match (diff, value > 0) {
        (true, true) => format!("+{value}"),
        _ => value.to_string(),
    }
}

pub(crate) fn view(panel: &MemoryPanel) -> Element {
    let snapshots = Arc::clone(&panel.snapshots);
    let mode = *panel.mode;
    let grouping = *panel.grouping;
    let recording = *panel.recording_stacks;
    let groupings = [
        CensusGrouping::CoarseType,
        CensusGrouping::AllocationStack,
        CensusGrouping::InvertedAllocationStack,
        CensusGrouping::InternalType,
    ];
    let bar = crate::widgets::bar([
        glyph(MaterialSymbol::PHOTO_CAMERA)
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.memory.take(&live);
                }
            })
            .tooltip(tr!("devtools.memory.take")),
        glyph(MaterialSymbol::FILE_OPEN)
            .on_press(|toolbox: &mut Toolbox| toolbox.memory.import())
            .tooltip(tr!("devtools.memory.import")),
        glyph(MaterialSymbol::RECYCLING)
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.memory.collect_garbage(&live);
                }
            })
            .tooltip(tr!("devtools.memory.gc")),
        crate::widgets::separator(),
        segmented(match mode {
            Mode::Census => 0,
            Mode::Dominators => 1,
            Mode::Diff => 2,
        })
        .segments([
            tr!("devtools.memory.census"),
            tr!("devtools.memory.dominators"),
            tr!("devtools.memory.diff"),
        ])
        .control_size(ControlSize::Small)
        .on_select(|toolbox: &mut Toolbox, index: usize| {
            if let Some(live) = toolbox.live().cloned() {
                let mode = [Mode::Census, Mode::Dominators, Mode::Diff][index.min(2)];
                toolbox.memory.set_mode(&live, mode);
            }
        })
        .any(),
        combo(
            groupings
                .iter()
                .position(|candidate| *candidate == grouping),
        )
        .options([
            tr!("devtools.memory.by-type"),
            tr!("devtools.memory.by-stack"),
            tr!("devtools.memory.by-inverted-stack"),
            tr!("devtools.memory.by-internal-type"),
        ])
        .control_size(ControlSize::Small)
        .enabled(mode != Mode::Dominators)
        .on_select(move |toolbox: &mut Toolbox, index: usize| {
            if let (Some(live), Some(grouping)) = (toolbox.live().cloned(), groupings.get(index)) {
                toolbox.memory.set_grouping(&live, *grouping);
            }
        })
        .width(190.0)
        .any(),
        row_of([
            checkbox(recording)
                .on_toggle(|toolbox: &mut Toolbox, _: bool| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.memory.toggle_stacks(&live);
                    }
                })
                .any(),
            text(tr!("devtools.memory.record-stacks"))
                .caption()
                .no_wrap()
                .any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
        spacer().grow(1.0).any(),
        search_field(&panel.filter)
            .placeholder(tr!("devtools.memory.filter"))
            .control_size(ControlSize::Small)
            .on_submit(|toolbox: &mut Toolbox| {
                if let (Some(live), Some(index)) =
                    (toolbox.live().cloned(), *toolbox.memory.selected)
                {
                    toolbox.memory.analyze(&live, index);
                }
            })
            .width(180.0)
            .any(),
    ]);
    if snapshots.is_empty() {
        return column_of([
            bar,
            status_page(MaterialSymbol::MEMORY, tr!("devtools.memory.empty"))
                .action(
                    button(text(tr!("devtools.memory.take")))
                        .primary()
                        .on_press(|toolbox: &mut Toolbox| {
                            if let Some(live) = toolbox.live().cloned() {
                                toolbox.memory.take(&live);
                            }
                        }),
                )
                .any(),
        ])
        .fill()
        .any();
    }
    let list = snapshot_list(panel);
    let body = match mode {
        Mode::Census => census_view(panel, false),
        Mode::Diff => census_view(panel, true),
        Mode::Dominators => dominators_view(panel),
    };
    column_of([bar, split(Axis::Horizontal, 0.2, list, body).fill().any()])
        .fill()
        .any()
}

fn snapshot_list(panel: &MemoryPanel) -> Element {
    let snapshots = Arc::clone(&panel.snapshots);
    let selected = *panel.selected;
    let diff = *panel.diff;
    let diffing = *panel.mode == Mode::Diff;
    let rows = snapshots.iter().map(|snapshot| {
        let index = snapshot.index;
        let total = snapshot
            .census
            .as_ref()
            .map(|census| census.total_bytes)
            .unwrap_or(0);
        let state = match &snapshot.state {
            SnapshotState::Saving => tr!("devtools.memory.saving").to_string(),
            SnapshotState::Reading => tr!("devtools.memory.reading").to_string(),
            SnapshotState::Ready => format_bytes(total.max(0) as u64),
        };
        let role = match diff {
            Some((first, _)) if diffing && first == index => " A",
            Some((_, second)) if diffing && second == index => " B",
            _ => "",
        };
        let chosen = selected == Some(index);
        let row = container(
            column_of([
                text(format!("{}{role}", snapshot.label))
                    .label()
                    .no_wrap()
                    .any(),
                text(state).caption().muted().no_wrap().any(),
            ])
            .min_width(0.0),
        )
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .background(match chosen {
            true => palette().selection.with_alpha(0.3),
            false => Color::rgba(0.0, 0.0, 0.0, 0.0),
        })
        .on_press(move |toolbox: &mut Toolbox| {
            let Some(live) = toolbox.live().cloned() else {
                return;
            };
            if *toolbox.memory.mode == Mode::Diff {
                let pair = match *toolbox.memory.diff {
                    Some((_, second)) => (second, index),
                    None => (index, index),
                };
                toolbox.memory.diff.set(Some(pair));
            }
            toolbox.memory.select(&live, index);
        })
        .fill_width();
        context_area(row, move || {
            vec![
                menu_item(tr!("devtools.memory.export"))
                    .on_press(move |toolbox: &mut Toolbox| toolbox.memory.export(index)),
                menu_item(tr!("devtools.memory.delete")).on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.memory.delete(&live, index);
                    }
                }),
            ]
        })
        .any()
    });
    scrollable(column_of(rows).fill_width()).fill().any()
}

fn census_view(panel: &MemoryPanel, diff: bool) -> Element {
    let census = match diff {
        true => (*panel.diff_census).clone(),
        false => panel
            .selected
            .and_then(|index| {
                panel
                    .snapshots
                    .iter()
                    .find(|snapshot| snapshot.index == index)
            })
            .and_then(|snapshot| snapshot.census.clone()),
    };
    let Some(census) = census else {
        return match diff {
            true => empty(
                MaterialSymbol::DIFFERENCE,
                tr!("devtools.memory.choose-diff"),
            ),
            false => container(spinner().extent(Length::px(18.0)))
                .center()
                .fill()
                .any(),
        };
    };
    let total = census.total_bytes.abs().max(1);
    let mut rows = Vec::new();
    census_rows(&census, 0, &panel.expanded, &mut rows);
    let specs = vec![
        Column::new(tr!("devtools.memory.total-bytes"), 0.14).end(),
        Column::new(Label::from("%"), 0.06).end(),
        Column::new(tr!("devtools.memory.bytes"), 0.12).end(),
        Column::new(tr!("devtools.memory.total-count"), 0.11).end(),
        Column::new(tr!("devtools.memory.count"), 0.09).end(),
        Column::new(tr!("devtools.memory.name"), 0.48),
    ];
    let header = table::plain_header(&specs);
    let rows = Arc::new(rows);
    let count = rows.len();
    let cells = Arc::clone(&rows);
    let named = Arc::clone(&rows);
    let list = lazy_column(count, move |slot| {
        let row = &cells[slot.index];
        let id = row.id;
        let name = container(tree::row(
            row.depth,
            row.expandable.then(|| tree::twisty(row.expanded).any()),
            code(row.name.clone()).any(),
        ));
        let name = match row.expandable {
            true => name
                .on_press(move |toolbox: &mut Toolbox| toolbox.memory.toggle(id))
                .any(),
            false => name.any(),
        };
        table::cells(
            &specs,
            vec![
                code(signed(row.total_bytes, diff)).any(),
                code(format!(
                    "{:.1}",
                    row.total_bytes as f64 * 100.0 / total as f64
                ))
                .muted()
                .any(),
                code(signed(row.bytes, diff)).any(),
                code(signed(row.total_count, diff)).any(),
                code(signed(row.count, diff)).any(),
                name,
            ],
        )
    })
    .uniform(ROW)
    .named(move |index| hash_of((named[index].id, named[index].depth)))
    .fill();
    column_of([header, list.any()]).fill().any()
}

fn dominators_view(panel: &MemoryPanel) -> Element {
    let Some(root) = panel
        .selected
        .and_then(|index| {
            panel
                .snapshots
                .iter()
                .find(|snapshot| snapshot.index == index)
        })
        .and_then(|snapshot| snapshot.dominators.clone())
    else {
        return container(spinner().extent(Length::px(18.0)))
            .center()
            .fill()
            .any();
    };
    let mut rows = Vec::new();
    dominator_rows(&root, 0, &panel.expanded, &mut rows);
    let total = root.retained_size.max(1);
    let specs = vec![
        Column::new(tr!("devtools.memory.retained"), 0.15).end(),
        Column::new(Label::from("%"), 0.07).end(),
        Column::new(tr!("devtools.memory.shallow"), 0.13).end(),
        Column::new(tr!("devtools.memory.name"), 0.65),
    ];
    let header = table::plain_header(&specs);
    let rows = Arc::new(rows);
    let count = rows.len();
    let cells = Arc::clone(&rows);
    let list = lazy_column(count, move |slot| {
        let row = &cells[slot.index];
        let id = row.id;
        let name = container(tree::row(
            row.depth,
            row.expandable.then(|| tree::twisty(row.expanded).any()),
            code(row.label.clone()).any(),
        ));
        let name = match row.expandable && row.depth > 0 {
            true => name
                .on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.memory.expand_dominator(&live, id);
                    }
                })
                .any(),
            false => name.any(),
        };
        table::cells(
            &specs,
            vec![
                code(format_bytes(row.retained)).any(),
                code(format!("{:.1}", row.retained as f64 * 100.0 / total as f64))
                    .muted()
                    .any(),
                code(format_bytes(row.shallow)).any(),
                name,
            ],
        )
    })
    .uniform(ROW)
    .fill();
    column_of([header, list.any()]).fill().any()
}
