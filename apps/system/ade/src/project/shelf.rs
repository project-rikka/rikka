use std::path::{Path, PathBuf};
use std::rc::Rc;

use ade_config::Pin;
use ade_thread::Summary;
use rikka_app::prelude::*;
use rikka_ui::{
    DragAction, DragEnd, DragOffer, Event, EventCtx, Handler, clear_drag_payload, has_drag_payload,
    take_drag_payload,
};
use rikka_widgets::{Lift, Reordered, Transfer, drop_zone};

use crate::frame;
use crate::labels;
use crate::project::sidebar::{Line, Standing};
use crate::project::state::Project;
use crate::workbench::{self, FrameId, ProjectId, Workbench};

const TREE: &str = "ade-shelf";
const GROUP: &str = "ade-project";

#[derive(Clone)]
struct ProjectDrag(PathBuf);

#[derive(Clone, Debug)]
enum Target {
    Project(PathBuf),
    Thread(Pin),
    Pinned(Pin),
    Nothing,
}

impl Target {
    fn is_project(&self) -> bool {
        matches!(self, Target::Project(_))
    }

    fn is_pinned(&self) -> bool {
        matches!(self, Target::Pinned(_))
    }
}

#[derive(Clone, Copy)]
enum Shift {
    Up,
    Down,
}

#[derive(Default)]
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
    let mut tree = Tree::default();
    pinned(&mut tree, workbench, here);
    let shelf: Rc<[PathBuf]> = workbench.shelf().into();
    for at in 0..shelf.len() {
        grow(&mut tree, workbench, here, frame, &shelf, at);
    }
    let Tree {
        items,
        targets,
        selected,
    } = tree;
    let targets: Rc<[Target]> = targets.into();
    let lifting = Rc::clone(&targets);
    let reordering = Rc::clone(&targets);
    let tearing = Handler::new(move |shared: &mut Shared<Workbench>| {
        if let Some(ProjectDrag(root)) = take_drag_payload() {
            frame::detach(shared, frame, root);
        }
    });
    let tree = list(items)
        .selected(selected)
        .on_select(move |workbench: &mut Workbench, index: usize| {
            pick(workbench, frame, targets.get(index).cloned());
        })
        .reorders(move |index| lift(&lifting, index))
        .on_reorder(move |workbench: &mut Workbench, reordered: Reordered| {
            reorder(workbench, &reordering, reordered);
        })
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
            .content_first(true)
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

fn lift(targets: &[Target], index: usize) -> Option<Lift> {
    let rows_where = |kind: fn(&Target) -> bool| {
        targets
            .iter()
            .enumerate()
            .filter(move |(_, target)| kind(target))
            .map(|(at, _)| at)
    };
    match targets.get(index)? {
        Target::Pinned(_) => {
            let pins = rows_where(Target::is_pinned);
            let end = pins.clone().next_back()? + 1;
            Some(Lift::new(index..index + 1, pins.chain([end])))
        }
        Target::Project(root) => {
            let heads = rows_where(Target::is_project);
            let end = heads
                .clone()
                .find(|head| *head > index)
                .unwrap_or(targets.len());
            Some(
                Lift::new(index..end, heads.chain([targets.len()]))
                    .offer(Transfer::offer(GROUP, &labels::file_name(root)))
                    .carrying(ProjectDrag(root.clone())),
            )
        }
        Target::Thread(_) | Target::Nothing => None,
    }
}

fn reorder(workbench: &mut Workbench, targets: &[Target], Reordered { rows, before }: Reordered) {
    match (targets.get(rows.start), targets.get(before)) {
        (Some(Target::Pinned(pin)), Some(Target::Pinned(next))) => {
            workbench.move_pin(pin, Some(next));
        }
        (Some(Target::Pinned(pin)), _) => workbench.move_pin(pin, None),
        (Some(Target::Project(root)), Some(Target::Project(next))) => {
            workbench.move_project(root, Some(next));
        }
        (Some(Target::Project(root)), _) => workbench.move_project(root, None),
        _ => skip_view(),
    }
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

fn pinned(tree: &mut Tree, workbench: &Workbench, here: &Project) {
    let lines: Vec<(&Pin, Line<'_>, Option<ProjectId>)> = workbench
        .pinned()
        .iter()
        .filter_map(|pin| {
            let (line, live) = pinned_line(workbench, pin)?;
            Some((pin, line, live))
        })
        .collect();
    if lines.is_empty() {
        return;
    }
    let shown: Rc<[Pin]> = lines.iter().map(|(pin, _, _)| (*pin).clone()).collect();
    tree.push(
        list_header(tr!("ade.shelf.pinned")).keyed("ade-shelf-pinned"),
        Target::Nothing,
    );
    for (at, (pin, line, live)) in lines.iter().enumerate() {
        if here.root() == pin.project && here.open_thread() == pin.thread {
            tree.selected = Some(tree.items.len());
        }
        tree.push(
            pinned_row(line, pin, *live, &shown, at),
            Target::Pinned((*pin).clone()),
        );
    }
    tree.push(
        list_header(tr!("ade.shelf.projects")).keyed("ade-shelf-projects"),
        Target::Nothing,
    );
}

fn pinned_line<'a>(workbench: &'a Workbench, pin: &Pin) -> Option<(Line<'a>, Option<ProjectId>)> {
    match workbench.live(&pin.project) {
        Some(id) => Some((workbench.project(id)?.line(&pin.thread)?, Some(id))),
        None => workbench
            .glance(&pin.project)?
            .iter()
            .find(|summary| summary.id() == pin.thread)
            .map(|summary| (resting(summary), None)),
    }
}

fn pinned_row(
    line: &Line<'_>,
    pin: &Pin,
    live: Option<ProjectId>,
    shown: &Rc<[Pin]>,
    at: usize,
) -> ListItem {
    let unpinning = pin.clone();
    let menu_pin = pin.clone();
    let shown = Rc::clone(shown);
    let item = list_item(title(line.thread))
        .keyed(pin.thread.as_str())
        .trailing(labels::file_name(&pin.project))
        .on_action(
            MaterialSymbol::KEEP_OFF,
            move |workbench: &mut Workbench| {
                workbench.unpin(&unpinning);
            },
        )
        .menu(move || pinned_menu(&menu_pin, live, &shown, at));
    marked(item, line.standing, resting_symbol(line.thread))
}

fn pinned_menu(pin: &Pin, live: Option<ProjectId>, shown: &[Pin], at: usize) -> Vec<MenuItem> {
    let unpinning = pin.clone();
    let moving = pin.clone();
    let [up, down] = shifting(shown, at, move |workbench, before| {
        workbench.move_pin(&moving, before);
    });
    let mut items = vec![
        menu_item(tr!("ade.shelf.unpin"))
            .icon(MaterialSymbol::KEEP_OFF)
            .on_press(move |workbench: &mut Workbench| workbench.unpin(&unpinning)),
        up,
        down,
    ];
    if let Some(id) = live {
        items.extend([menu_separator(), deleting(pin, id)]);
    }
    items
}

fn grow(
    tree: &mut Tree,
    workbench: &Workbench,
    here: &Project,
    frame: FrameId,
    shelf: &Rc<[PathBuf]>,
    at: usize,
) {
    let root = &shelf[at];
    let live = workbench.live(root);
    let project = live.and_then(|id| workbench.project(id));
    let current = here.root() == root.as_path();
    let folded = workbench.is_folded(root);
    let standing = match project {
        Some(project) => project.standing(),
        None => workbench
            .glance(root)
            .into_iter()
            .flatten()
            .map(|summary| Standing::from(summary.unseen()))
            .max()
            .unwrap_or_default(),
    };
    tree.push(
        header(shelf, at, frame, current, folded, standing),
        Target::Project(root.clone()),
    );
    if folded {
        return;
    }
    let unpinned = |thread: &str| !workbench.is_pinned(root, thread);
    match (project, live) {
        (Some(project), Some(id)) => match project.lines() {
            Some(lines) if lines.is_empty() => tree.push(empty(root), Target::Nothing),
            Some(lines) => {
                for line in lines.iter().filter(|line| unpinned(line.thread.id())) {
                    if current && line.thread.id() == here.open_thread() {
                        tree.selected = Some(tree.items.len());
                    }
                    let pin = pin_of(root, line.thread);
                    tree.push(thread(line, &pin, Some(id)), Target::Thread(pin));
                }
            }
            None => tree.push(reading(root), Target::Nothing),
        },
        _ => match workbench.glance(root) {
            Some([]) => tree.push(empty(root), Target::Nothing),
            Some(listed) => {
                for summary in listed.iter().filter(|summary| unpinned(summary.id())) {
                    let pin = pin_of(root, summary);
                    tree.push(thread(&resting(summary), &pin, None), Target::Thread(pin));
                }
            }
            None => tree.push(reading(root), Target::Nothing),
        },
    }
}

fn header(
    shelf: &Rc<[PathBuf]>,
    at: usize,
    frame: FrameId,
    current: bool,
    folded: bool,
    standing: Standing,
) -> ListItem {
    let root = &shelf[at];
    let folding = root.clone();
    let detaching = root.clone();
    let menu_shelf = Rc::clone(shelf);
    let item = list_item(labels::file_name(root))
        .keyed(("ade-shelf-project", root))
        .expanded(!folded)
        .on_expand(move |workbench: &mut Workbench| workbench.fold(&folding, !folded))
        .on_action(
            MaterialSymbol::OPEN_IN_NEW,
            move |shared: &mut Shared<Workbench>| frame::detach(shared, frame, detaching.clone()),
        )
        .menu(move || menu(&menu_shelf, at, frame));
    let resting = match current {
        true => MaterialSymbol::FOLDER_OPEN,
        false => MaterialSymbol::FOLDER,
    };
    marked(item, standing, resting)
}

fn marked(item: ListItem, standing: Standing, resting: MaterialSymbol) -> ListItem {
    match standing {
        Standing::Asking => item.icon(MaterialSymbol::HELP).tint(palette().warning),
        Standing::Working => item.busy(true),
        Standing::Failed => item.icon(MaterialSymbol::ERROR).tint(palette().danger),
        Standing::Finished => item.unread(true),
        Standing::Commands => item.icon(MaterialSymbol::TERMINAL),
        Standing::Settled => item.icon(resting),
    }
}

fn menu(shelf: &[PathBuf], at: usize, frame: FrameId) -> Vec<MenuItem> {
    let root = &shelf[at];
    let beginning = root.clone();
    let detaching = root.clone();
    let forgetting = root.clone();
    let moving = root.clone();
    let [up, down] = shifting(shelf, at, move |workbench, before| {
        workbench.move_project(&moving, before.map(PathBuf::as_path));
    });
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
        up,
        down,
        menu_separator(),
        menu_item(tr!("ade.shelf.remove"))
            .icon(MaterialSymbol::CLOSE)
            .on_press(move |workbench: &mut Workbench| workbench.forget(&forgetting)),
    ]
}

fn shifting<T: Clone + 'static>(
    listed: &[T],
    at: usize,
    apply: impl Fn(&mut Workbench, Option<&T>) + 'static,
) -> [MenuItem; 2] {
    let apply = Rc::new(apply);
    let item = |label: Label, symbol: MaterialSymbol, shift: Shift| {
        let before = shifted(listed, at, shift);
        let apply = Rc::clone(&apply);
        menu_item(label)
            .icon(symbol)
            .enabled(before.is_some())
            .on_press(move |workbench: &mut Workbench| {
                if let Some(before) = &before {
                    apply(workbench, before.as_ref());
                }
            })
    };
    [
        item(
            tr!("ade.shelf.move-up"),
            MaterialSymbol::ARROW_UPWARD,
            Shift::Up,
        ),
        item(
            tr!("ade.shelf.move-down"),
            MaterialSymbol::ARROW_DOWNWARD,
            Shift::Down,
        ),
    ]
}

fn shifted<T: Clone>(listed: &[T], at: usize, shift: Shift) -> Option<Option<T>> {
    match shift {
        Shift::Up => at.checked_sub(1).map(|above| listed.get(above).cloned()),
        Shift::Down => (at + 1 < listed.len()).then(|| listed.get(at + 2).cloned()),
    }
}

fn resting(summary: &Summary) -> Line<'_> {
    Line {
        thread: summary,
        standing: Standing::from(summary.unseen()),
    }
}

fn pin_of(root: &Path, summary: &Summary) -> Pin {
    Pin {
        project: root.to_owned(),
        thread: summary.id().to_owned(),
    }
}

fn title(summary: &Summary) -> Label {
    match summary.title().is_empty() {
        true => tr!("ade.sidebar.untitled"),
        false => Label::from(summary.title()),
    }
}

fn resting_symbol(summary: &Summary) -> MaterialSymbol {
    match summary.worktree() {
        Some(_) => MaterialSymbol::CALL_SPLIT,
        None => MaterialSymbol::CHAT_BUBBLE,
    }
}

fn thread(line: &Line<'_>, pin: &Pin, live: Option<ProjectId>) -> ListItem {
    let item = list_item(title(line.thread))
        .keyed(line.thread.id())
        .depth(1)
        .trailing(labels::time_ago(line.thread.updated()));
    let item = match live {
        Some(id) => {
            let doomed = pin.clone();
            item.on_action(MaterialSymbol::DELETE, move |_: &mut Workbench| {
                delete(id, doomed.clone());
            })
        }
        None => item,
    };
    let menu_pin = pin.clone();
    let item = item.menu(move || thread_menu(&menu_pin, live));
    marked(item, line.standing, resting_symbol(line.thread))
}

fn thread_menu(pin: &Pin, live: Option<ProjectId>) -> Vec<MenuItem> {
    let pinning = pin.clone();
    let mut items = vec![
        menu_item(tr!("ade.shelf.pin"))
            .icon(MaterialSymbol::KEEP)
            .on_press(move |workbench: &mut Workbench| workbench.pin(pinning.clone())),
    ];
    if let Some(id) = live {
        items.extend([menu_separator(), deleting(pin, id)]);
    }
    items
}

fn deleting(pin: &Pin, id: ProjectId) -> MenuItem {
    let doomed = pin.clone();
    menu_item(tr!("ade.shelf.delete"))
        .icon(MaterialSymbol::DELETE)
        .on_press(move |_: &mut Workbench| delete(id, doomed.clone()))
}

fn delete(id: ProjectId, pin: Pin) {
    workbench::within(id, move |project, setup| {
        project.delete(pin.thread.clone());
        setup.config.unpin(&pin.project, &pin.thread);
    });
}

fn reading(root: &Path) -> ListItem {
    list_item(tr!("ade.sidebar.reading"))
        .keyed(("ade-shelf-reading", root))
        .depth(1)
        .enabled(false)
}

fn empty(root: &Path) -> ListItem {
    list_item(tr!("ade.sidebar.no-threads"))
        .keyed(("ade-shelf-empty", root))
        .depth(1)
        .enabled(false)
}

fn pick(workbench: &mut Workbench, frame: FrameId, target: Option<Target>) {
    let here = scope_key::<ProjectId>();
    match target {
        Some(Target::Thread(pin) | Target::Pinned(pin)) if here == workbench.live(&pin.project) => {
            workbench.work_here(|project, setup| project.choose(pin.thread, setup));
        }
        Some(Target::Thread(pin) | Target::Pinned(pin)) => {
            workbench.choose_in(frame, pin.project, pin.thread);
        }
        Some(Target::Project(root)) if here != workbench.live(&root) => {
            workbench.show(frame, root);
        }
        Some(Target::Project(_) | Target::Nothing) | None => skip_view(),
    }
}
