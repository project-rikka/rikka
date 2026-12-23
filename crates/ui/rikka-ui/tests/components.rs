use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Color, Size};
use rikka_ui::{
    Element, Fetch, Layout, Length, PaintCtx, Rendering, State, TextDocument, TextRun, Tracked,
    TrackedVec, TypedUi, View, Widget, act_keyed, component, component_with, fetch, scope_keyed,
    stats, text,
};

use crate::support::wakes;

const VIEW: Size = Size::new(240.0, 200.0);
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);

thread_local! {
    static VIEWED: RefCell<Vec<(&'static str, u32)>> = const { RefCell::new(Vec::new()) };
}

fn viewed(name: &'static str) {
    VIEWED.with(|viewed| {
        let mut viewed = viewed.borrow_mut();
        match viewed
            .iter_mut()
            .find(|(viewed_name, _)| *viewed_name == name)
        {
            Some((_, count)) => *count += 1,
            None => viewed.push((name, 1)),
        }
    });
}

fn views(name: &'static str) -> u32 {
    VIEWED.with(|viewed| {
        viewed
            .borrow()
            .iter()
            .find(|(viewed_name, _)| *viewed_name == name)
            .map_or(0, |(_, count)| *count)
    })
}

struct Pile;

impl Widget for Pile {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column().width(Length::FILL)
    }
}

fn pile(children: Vec<Element>) -> Element {
    Element::with_children(Pile, children)
}

struct Harness<S: State> {
    ui: TypedUi<S>,
    scene: Scene,
}

impl<S: State> Harness<S> {
    fn new(ui: TypedUi<S>) -> Self {
        let mut harness = Harness {
            ui,
            scene: Scene::new(),
        };
        harness.ui.set_viewport(VIEW, 1.0);
        harness.frame();
        harness
    }

    fn frame(&mut self) {
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(Instant::now()));
    }

    fn shows(&self, needle: &str) -> bool {
        self.ui.dump().contains(needle)
    }
}

#[derive(Default, State)]
struct Mailbox {
    unread: Tracked<u32>,
    #[state]
    list: MessageList,
}

#[derive(Default, State)]
struct MessageList {
    subjects: TrackedVec<String>,
}

fn mailbox(mailbox: &Mailbox) -> impl View {
    viewed("mailbox");
    pile(vec![
        text(format!("{} unread", *mailbox.unread)).build(),
        component(|mailbox: &Mailbox| &mailbox.list, list),
    ])
}

fn list(list: &MessageList) -> impl View {
    viewed("list");
    pile(
        list.subjects
            .iter()
            .map(|subject| text(subject.clone()).build())
            .collect(),
    )
}

#[test]
fn unchanged_component_is_not_rebuilt() {
    let mut harness = Harness::new(TypedUi::new(Mailbox::default(), mailbox, Theme::dark()));
    assert_eq!((views("mailbox"), views("list")), (1, 1));

    let before = stats::snapshot();
    harness
        .ui
        .start(|mailbox: &mut Mailbox| *mailbox.unread += 3);
    harness.frame();
    let spent = stats::snapshot().since(before);

    assert!(harness.shows("3 unread"));
    assert_eq!(views("mailbox"), 2);
    assert_eq!((spent.components, spent.retained), (0, 1));

    let before = stats::snapshot();
    harness
        .ui
        .start(|list: &mut MessageList| list.subjects.push("hello".to_owned()));
    harness.frame();
    let spent = stats::snapshot().since(before);

    assert!(harness.shows("hello"));
    assert_eq!(views("mailbox"), 2);
    assert_eq!(spent.components, 1);
}

#[derive(State)]
struct Inbox {
    letters: TrackedVec<String>,
}

fn inbox(inbox: &Inbox) -> impl View {
    viewed("inbox");
    pile(
        (0..inbox.letters.len())
            .map(|index| component_with(|inbox: &Inbox| inbox, index, envelope).keyed(index))
            .collect(),
    )
}

fn envelope(inbox: &Inbox, index: &usize) -> impl View {
    viewed(["envelope 0", "envelope 1", "envelope 2"][*index]);
    text(inbox.letters.get(*index).cloned().unwrap_or_default())
}

#[test]
fn element_change_rebuilds_only_readers() {
    let letters = ["one", "two", "three"].map(str::to_owned).to_vec();
    let mut harness = Harness::new(TypedUi::new(
        Inbox {
            letters: TrackedVec::from(letters),
        },
        inbox,
        Theme::dark(),
    ));

    let before = stats::snapshot();
    harness
        .ui
        .start(|inbox: &mut Inbox| inbox.letters[1] = "changed".to_owned());
    harness.frame();
    let spent = stats::snapshot().since(before);

    assert!(harness.shows("changed"));
    assert_eq!(views("inbox"), 1);
    assert_eq!(
        (
            views("envelope 0"),
            views("envelope 1"),
            views("envelope 2")
        ),
        (1, 2, 1)
    );
    assert!(spent.elements <= 2, "{} elements", spent.elements);
}

const LANDED: &str = "a component's own fetch";

#[derive(Default, State)]
struct Page {
    title: Tracked<String>,
}

fn page(_: &Page) -> impl View {
    viewed("page");
    pile(vec![
        component(|page: &Page| page, asking),
        component(|page: &Page| page, quiet),
    ])
}

fn asking(_: &Page) -> impl View {
    viewed("asking");
    let answer: Fetch<String> = fetch(LANDED, || async {
        Ok::<String, String>("landed".to_owned())
    });
    text(answer.ready().map_or("waiting", String::as_str).to_owned())
}

fn quiet(page: &Page) -> impl View {
    viewed("quiet");
    text((*page.title).clone())
}

#[test]
fn landed_job_rebuilds_only_requester() {
    let mut ui = TypedUi::new(Page::default(), page, Theme::dark());
    let woken = wakes(&mut ui);
    let mut harness = Harness::new(ui);
    while !harness.shows("landed") {
        assert!(woken.wait(FETCH_TIMEOUT), "fetch did not finish");
        harness.frame();
    }

    assert_eq!((views("page"), views("quiet")), (1, 1));
    assert!(views("asking") >= 2);
}

struct Reading {
    document: TextDocument,
    painted: Rc<RefCell<String>>,
    paints: Rc<Cell<u32>>,
}

impl Widget for Reading {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(20.0))
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        self.paints.set(self.paints.get() + 1);
        let needle = self.document.text();
        ctx.draw_text(
            ctx.bounds(),
            TextRun::new(needle.clone(), 12.0),
            Color::WHITE,
        );
        *self.painted.borrow_mut() = needle;
    }

    fn same(&self, other: &Self) -> bool {
        self.document.same(&other.document) && Rc::ptr_eq(&self.paints, &other.paints)
    }
}

#[derive(Default, State)]
struct Notebook {
    document: TextDocument,
    painted: Rc<RefCell<String>>,
    paints: Rc<Cell<u32>>,
}

fn notebook(notebook: &Notebook) -> impl View {
    Element::new(Reading {
        document: notebook.document.clone(),
        painted: Rc::clone(&notebook.painted),
        paints: Rc::clone(&notebook.paints),
    })
}

#[test]
fn external_document_change_repaints() {
    let mut harness = Harness::new(TypedUi::new(Notebook::default(), notebook, Theme::dark()));
    let paints = harness.ui.state().paints.get();

    harness.ui.state().document.insert("written elsewhere");

    assert!(harness.ui.needs_render());
    harness.frame();
    assert_eq!(
        harness.ui.state().painted.borrow().as_str(),
        "written elsewhere"
    );
    assert_eq!(harness.ui.state().paints.get(), paints + 1);
}

thread_local! {
    static BORN: Cell<u32> = const { Cell::new(0) };
}

struct Birth;

impl Default for Birth {
    fn default() -> Self {
        BORN.with(|born| born.set(born.get() + 1));
        Birth
    }
}

struct Keepsake;

impl Widget for Keepsake {
    type State = Birth;

    fn layout(&self) -> Layout {
        Layout::row()
            .width(Length::px(10.0))
            .height(Length::px(10.0))
    }
}

#[derive(Default, State)]
struct Shelf {
    outer: Option<&'static str>,
    shelved: Tracked<u32>,
    #[state]
    drawer: Drawer,
}

#[derive(Default, State)]
struct Drawer {
    opened: Tracked<u32>,
    label: Tracked<&'static str>,
}

fn shelf(shelf: &Shelf) -> impl View {
    let keepsake = component(|shelf: &Shelf| &shelf.drawer, drawer);
    let keepsake = match shelf.outer {
        Some(outer) => keepsake.keyed(outer),
        None => keepsake,
    };
    pile(vec![
        text(format!("{} shelved", *shelf.shelved)).build(),
        keepsake,
    ])
}

fn drawer(drawer: &Drawer) -> impl View {
    let _ = *drawer.opened;
    Element::new(Keepsake).keyed(("keepsake", *drawer.label))
}

#[test]
fn component_with_keyed_output_keeps_its_node() {
    for outer in [Some("drawer"), None] {
        BORN.with(|born| born.set(0));
        let shelf = Shelf {
            outer,
            ..Shelf::default()
        };
        let mut harness = Harness::new(TypedUi::new(shelf, self::shelf, Theme::dark()));

        harness.ui.start(|shelf: &mut Shelf| *shelf.shelved += 1);
        harness.frame();
        harness.ui.start(|drawer: &mut Drawer| *drawer.opened += 1);
        harness.frame();
        harness.ui.start(|shelf: &mut Shelf| *shelf.shelved += 1);
        harness.frame();

        assert_eq!(BORN.with(Cell::get), 1, "outer key {outer:?}");
    }
}

#[test]
fn component_output_with_another_key_remounts() {
    BORN.with(|born| born.set(0));
    let shelf = Shelf {
        outer: Some("drawer"),
        ..Shelf::default()
    };
    let mut harness = Harness::new(TypedUi::new(shelf, self::shelf, Theme::dark()));

    harness
        .ui
        .start(|drawer: &mut Drawer| *drawer.label = "relabelled");
    harness.frame();
    harness.ui.start(|shelf: &mut Shelf| *shelf.shelved += 1);
    harness.frame();

    assert_eq!(BORN.with(Cell::get), 2);
}

#[derive(Default, State)]
struct Cabinet {
    drawers: Tracked<Vec<Drawer>>,
}

impl Cabinet {
    fn first(&mut self, _: ()) -> Option<&mut Drawer> {
        self.drawers.nested_mut().first_mut()
    }
}

fn cabinet(cabinet: &Cabinet) -> impl View {
    viewed("cabinet");
    pile(vec![
        text(format!("{} drawers", cabinet.drawers.len())).build(),
        scope_keyed(
            (),
            Cabinet::first,
            component(|drawer: &Drawer| drawer, count),
        ),
    ])
}

fn count(drawer: &Drawer) -> impl View {
    viewed("count");
    text(format!("opened {}", *drawer.opened))
}

#[test]
fn nested_state_in_a_tracked_container_rebuilds_only_its_reader() {
    let state = Cabinet {
        drawers: Tracked::new(vec![Drawer::default()]),
    };
    let mut harness = Harness::new(TypedUi::new(state, cabinet, Theme::dark()));
    assert_eq!((views("cabinet"), views("count")), (1, 1));

    harness.ui.start(|_: &mut Cabinet| {
        act_keyed((), Cabinet::first, |drawer: &mut Drawer| {
            *drawer.opened += 1
        });
    });
    harness.frame();
    assert!(harness.shows("opened 1"));
    assert_eq!((views("cabinet"), views("count")), (1, 2));
}
