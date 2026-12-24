use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::column;
use rikka_widgets::*;

const VIEW: Size = Size::new(480.0, 200.0);
const SETTLED: Duration = Duration::from_secs(5);
const PASSES: usize = 3;
const NUDGE: Point = Point::new(0.5, 0.0);
const TEXT: &str = "alpha beta gamma\nlast line";
const BETA: usize = 6;
const GAMMA: usize = 11;
const LAST: usize = 17;

#[derive(State)]
struct Sheet {
    document: TextDocument,
}

fn editor_view(sheet: &Sheet) -> Element {
    text_editor(&sheet.document)
        .autofocus(true)
        .grow(1.0)
        .build()
}

struct Harness {
    ui: TypedUi<Sheet>,
    scene: Scene,
    clock: Instant,
}

impl Harness {
    fn new(view: fn(&Sheet) -> Element) -> Self {
        let document = TextDocument::new(TEXT);
        document.place_caret(0, false);
        let mut harness = Self {
            ui: TypedUi::new(Sheet { document }, view, Theme::dark()),
            scene: Scene::new(),
            clock: Instant::now(),
        };
        harness.ui.set_viewport(VIEW, 1.0);
        harness.settle();
        harness
    }

    fn settle(&mut self) {
        for _ in 0..PASSES {
            self.clock += SETTLED;
            self.ui
                .render(Rendering::new(&mut self.scene).with_time(self.clock));
        }
    }

    fn document(&self) -> TextDocument {
        self.ui.state().document.clone()
    }

    fn boundary(&mut self, offset: usize) -> Point {
        self.document().place_caret(offset, false);
        self.settle();
        self.ui.caret().expect("focused caret").center()
    }

    fn within(&mut self, character: usize, share: f32) -> Point {
        let start = self.boundary(character);
        let end = self.boundary(character + 1);
        let at = Point::new(start.x + (end.x - start.x) * share, start.y);
        self.document().place_caret(0, false);
        self.settle();
        at
    }

    fn pressed(&mut self, at: Point, modifiers: Modifiers) {
        self.ui.handle_event(Event::PointerMoved(at));
        self.ui.handle_event(Event::PointerPressed {
            position: at,
            button: PointerButton::Primary,
            modifiers,
        });
    }

    fn released(&mut self, at: Point) {
        self.ui.handle_event(Event::PointerReleased {
            position: at,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        });
    }

    fn clicks(&mut self, at: Point, count: usize) {
        for _ in 0..count {
            self.pressed(at, Modifiers::NONE);
            self.released(at);
        }
        self.settle();
    }

    fn moved(&mut self, to: Point) {
        self.ui.handle_event(Event::PointerMoved(to));
        self.settle();
    }

    fn selected(&self) -> String {
        self.document().selected_text()
    }
}

#[test]
fn double_click_selects_the_word_under_the_pointer() {
    for (character, share, word) in [
        (BETA + 1, 0.5, "beta"),
        (BETA + 3, 0.75, "beta"),
        (BETA, 0.25, "beta"),
        (GAMMA - 1, 0.25, " "),
        (GAMMA, 0.25, "gamma"),
        (BETA - 1, 0.75, " "),
    ] {
        let mut harness = Harness::new(editor_view);
        let at = harness.within(character, share);
        harness.clicks(at, 2);
        assert_eq!(harness.selected(), word, "{character} at {share}");
    }
}

#[test]
fn triple_click_selects_the_whole_line() {
    for (character, line) in [(BETA + 1, "alpha beta gamma\n"), (LAST + 2, "last line")] {
        let mut harness = Harness::new(editor_view);
        let at = harness.within(character, 0.5);
        harness.clicks(at, 3);
        assert_eq!(harness.selected(), line, "{character}");

        harness.moved(at + NUDGE);
        assert_eq!(harness.selected(), line, "{character} after a nudge");
    }
}

#[derive(State)]
struct Letter {
    title: TextDocument,
    body: TextDocument,
}

fn letter_view(letter: &Letter) -> Element {
    column! {
        text(letter.title.text());
        component(|letter: &Letter| letter, |letter: &Letter| {
            text_editor(&letter.body).size(Length::FILL, 100.0)
        });
    }
    .fill_width()
    .build()
}

#[test]
fn an_editor_its_component_keeps_follows_its_document() {
    let (title, body) = (TextDocument::new("title"), TextDocument::new("some text"));
    let mut ui = TypedUi::new(
        Letter {
            title: title.clone(),
            body: body.clone(),
        },
        letter_view,
        Theme::dark(),
    );
    let mut scene = Scene::new();
    ui.set_viewport(VIEW, 1.0);
    ui.render(&mut scene);

    let changes: [fn(&TextDocument) -> bool; 2] = [
        |body| body.place_caret(4, false),
        |body| body.insert("thing"),
    ];
    for change in changes {
        assert!(change(&body));
        ui.render(&mut scene);
        title.insert("!");
        ui.render(&mut scene);
        let shown = ui.dump();
        assert!(shown.contains(&body.text()), "{shown}");
    }
}
