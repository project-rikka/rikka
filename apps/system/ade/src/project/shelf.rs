use std::path::{Path, PathBuf};
use std::rc::Rc;

use ade_thread::Summary;
use rikka_app::prelude::*;
use rikka_theme::Theme;
use rikka_ui::{
    DragAction, DragActions, DragEnd, DragOffer, DragStart, Event, EventCtx, Handler,
    clear_drag_payload, has_drag_payload, set_drag_payload, take_drag_payload,
};
use rikka_widgets::{Transfer, drag_chip, drop_zone};

use crate::agents::Doing;
use crate::frame;
use crate::labels;
use crate::project::sidebar::Line;
use crate::project::state::Project;
use crate::workbench::{FrameId, ProjectId, Workbench};

const TREE: &str = "ade-shelf";
const GROUP: &str = "ade-project";

struct ProjectDrag(PathBuf);

#[derive(Clone, Debug)]
enum Target {
    Project(PathBuf),
    Thread(PathBuf, String),
    Nothing,
}

struct Tree {
    items: Vec<ListItem>,
    targets: Vec<Target>,
    selected: Option<usize>,
}

impl Tree {
    fn push(&mut self, item: ListItem, target: Target) {
        self.items.push(item);
        self.targets.push(target);
    }
}

pub(super) fn view(workbench: &Workbench, here: &Project, frame: FrameId) -> Element {
    let mut tree = Tree {
        items: Vec::new(),
        targets: Vec::new(),
        selected: None,
    };
    for root in workbench.shelf() {
        grow(&mut tree, workbench, here, frame, root);
    }
    let targets: Rc<[Target]> = tree.targets.into();
    let lifting = Rc::clone(&targets);
    let tearing = Handler::new(move |shared: &mut Shared<Workbench>| {
        if let Some(ProjectDrag(root)) = take_drag_payload() {
            frame::detach(shared, frame, root);
        }
    });
    let tree = list(tree.items)
        .selected(tree.selected)
        .on_select(move |workbench: &mut Workbench, index: usize| {
            pick(workbench, frame, targets.get(index).cloned());
        })
        .drags(move |index, theme| lift(lifting.get(index), theme))
        .on_pointer(move |event, ctx, _| {
            if let Event::DragEnded(end) = event {
                ended(*end, ctx, &tearing);
            }
            false
        })
        .place(&here.places().threads)
        .fill();
    motion::swap(
        TREE,
        drop_zone(tree)
            .accepts(|offer: &DragOffer| Transfer::accepts(GROUP, offer))
            .on_drop(
                move |workbench: &mut Workbench, _: DragOffer, _: DragAction| {
                    match take_drag_payload::<ProjectDrag>() {
                        Some(ProjectDrag(root)) => workbench.take_over(frame, root),
                        None => skip_view(),
                    }
                },
            )
            .fill(),
    )
}

fn lift(target: Option<&Target>, theme: &Theme) -> Option<DragStart> {
    let Some(Target::Project(root)) = target else {
        return None;
    };
    let name = labels::file_name(root);
    set_drag_payload(ProjectDrag(root.clone()));
    Some(
        DragStart::new(
            Transfer::offer(GROUP, &name),
            drag_chip(theme.clone(), MaterialSymbol::FOLDER, &name),
        )
        .actions(DragActions::MOVE),
    )
}

fn ended(end: DragEnd, ctx: &mut EventCtx<'_>, tearing: &Handler) {
    match end {
        DragEnd::Nowhere if has_drag_payload() => {
            ctx.call(tearing, ());
        }
        DragEnd::Nowhere | DragEnd::Landed(_) => {}
        DragEnd::Aborted => clear_drag_payload(),
    }
}

fn grow(tree: &mut Tree, workbench: &Workbench, here: &Project, frame: FrameId, root: &Path) {
    let live = workbench.live(root);
    let project = live.and_then(|id| workbench.project(id));
    let current = here.root() == root;
    let folded = workbench.is_folded(root);
    let doing = live
        .and_then(|id| workbench.roster().agents(id))
        .and_then(|agents| agents.doing());
    tree.push(
        header(root, frame, current, folded, doing),
        Target::Project(root.to_owned()),
    );
    if folded {
        return;
    }
    match (project, live) {
        (Some(project), Some(id)) => match project.lines() {
            Some(lines) if lines.is_empty() => tree.push(empty(), Target::Nothing),
            Some(lines) => {
                for line in &lines {
                    if current && line.thread.id() == here.open_thread() {
                        tree.selected = Some(tree.items.len());
                    }
                    tree.push(
                        thread(line, Some(id)),
                        Target::Thread(root.to_owned(), line.thread.id().to_owned()),
                    );
                }
            }
            None => tree.push(reading(), Target::Nothing),
        },
        _ => match workbench.glance(root) {
            Some([]) => tree.push(empty(), Target::Nothing),
            Some(listed) => {
                for summary in listed {
                    tree.push(
                        thread(&resting(summary), None),
                        Target::Thread(root.to_owned(), summary.id().to_owned()),
                    );
                }
            }
            None => tree.push(reading(), Target::Nothing),
        },
    }
}

fn header(
    root: &Path,
    frame: FrameId,
    current: bool,
    folded: bool,
    doing: Option<Doing>,
) -> ListItem {
    let folding = root.to_owned();
    let detaching = root.to_owned();
    let menu_root = root.to_owned();
    let item = list_item(labels::file_name(root))
        .keyed(("ade-shelf-project", root))
        .expanded(!folded)
        .on_expand(move |workbench: &mut Workbench| workbench.fold(&folding, !folded))
        .on_action(
            MaterialSymbol::OPEN_IN_NEW,
            move |shared: &mut Shared<Workbench>| frame::detach(shared, frame, detaching.clone()),
        )
        .menu(move || menu(&menu_root, frame));
    match (doing, current) {
        (Some(Doing::Asking), _) => item.icon(MaterialSymbol::HELP).tint(palette().warning),
        (Some(Doing::Working), _) => item.busy(true).tint(palette().accent),
        (None, true) => item.icon(MaterialSymbol::FOLDER_OPEN),
        (None, false) => item.icon(MaterialSymbol::FOLDER),
    }
}

fn menu(root: &Path, frame: FrameId) -> Vec<MenuItem> {
    let beginning = root.to_owned();
    let detaching = root.to_owned();
    let forgetting = root.to_owned();
    vec![
        menu_item(tr!("ade.shelf.new-thread"))
            .icon(MaterialSymbol::ADD)
            .on_press(move |workbench: &mut Workbench| {
                workbench.begin_in(frame, beginning.clone());
            }),
        menu_item(tr!("ade.shelf.new-window"))
            .icon(MaterialSymbol::OPEN_IN_NEW)
            .on_press(move |shared: &mut Shared<Workbench>| {
                frame::detach(shared, frame, detaching.clone());
            }),
        menu_separator(),
        menu_item(tr!("ade.shelf.remove"))
            .icon(MaterialSymbol::CLOSE)
            .on_press(move |workbench: &mut Workbench| workbench.forget(&forgetting)),
    ]
}

fn resting(summary: &Summary) -> Line<'_> {
    Line {
        thread: summary,
        in_worktree: summary.worktree().is_some(),
        running: false,
        asking: false,
        wrong: false,
    }
}

fn thread(line: &Line<'_>, live: Option<ProjectId>) -> ListItem {
    let title = match line.thread.title().is_empty() {
        true => tr!("ade.sidebar.untitled"),
        false => Label::from(line.thread.title()),
    };
    let item = list_item(title)
        .keyed(line.thread.id())
        .depth(1)
        .trailing(labels::time_ago(line.thread.updated()));
    let item = match live {
        Some(id) => {
            let deleting = line.thread.id().to_owned();
            item.on_action(MaterialSymbol::DELETE, move |workbench: &mut Workbench| {
                let deleting = deleting.clone();
                workbench.within(id, move |project, _| project.delete(deleting.clone()));
            })
        }
        None => item,
    };
    match (line.running, line.asking, line.wrong, line.in_worktree) {
        (true, true, _, _) => item.icon(MaterialSymbol::HELP).tint(palette().warning),
        (true, false, _, _) => item.busy(true).tint(palette().accent),
        (false, _, true, _) => item.icon(MaterialSymbol::ERROR).tint(palette().danger),
        (false, _, false, true) => item.icon(MaterialSymbol::CALL_SPLIT),
        (false, _, false, false) => item.icon(MaterialSymbol::CHAT_BUBBLE),
    }
}

fn reading() -> ListItem {
    list_item(tr!("ade.sidebar.reading"))
        .depth(1)
        .enabled(false)
}

fn empty() -> ListItem {
    list_item(tr!("ade.sidebar.no-threads"))
        .depth(1)
        .enabled(false)
}

fn pick(workbench: &mut Workbench, frame: FrameId, target: Option<Target>) {
    let here = scope_key::<ProjectId>();
    match target {
        Some(Target::Thread(root, thread)) if here == workbench.live(&root) => {
            workbench.work_here(|project, setup| project.choose(thread, setup));
        }
        Some(Target::Thread(root, thread)) => workbench.choose_in(frame, root, thread),
        Some(Target::Project(root)) if here != workbench.live(&root) => {
            workbench.show(frame, root);
        }
        Some(Target::Project(_) | Target::Nothing) | None => skip_view(),
    }
}
