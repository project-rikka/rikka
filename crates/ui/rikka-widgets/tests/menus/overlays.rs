use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const VIEW: Size = Size::new(400.0, 300.0);
const TRIGGER: &str = "trigger";

const LONG: usize = 40;

#[derive(Debug)]
struct Ground;

impl Widget for Ground {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::row()
            .size(Length::FILL, Length::FILL)
            .placed_at(rikka_types::Point::ZERO)
    }

    fn paint(&self, _state: &mut (), _ctx: &mut PaintCtx<'_>) {}

    fn event(&self, _state: &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed {
            button: PointerButton::Secondary,
            position,
            ..
        } = event
        {
            let at = *position;
            ctx.run(move |probe: &mut Probe| {
                probe.open = true;
                probe.right_presses.push(at);
            });
        }
    }
}

#[derive(State)]
struct Probe {
    open: bool,
    long: bool,
    opens: u32,
    dismissals: u32,
    chosen: Option<usize>,
    text: TextDocument,
    blurs: u32,
    right_presses: Vec<Point>,
}

impl Probe {
    fn new() -> Self {
        Self {
            open: false,
            long: false,
            opens: 0,
            dismissals: 0,
            chosen: None,
            text: TextDocument::new("rikka"),
            blurs: 0,
            right_presses: Vec::new(),
        }
    }

    fn open(&mut self) {
        self.open = true;
        self.opens += 1;
    }
}

fn probing(probe: &Probe) -> impl View {
    let mut stage = column! {
        Element::new(Ground);
        button(text("open")).on_press(Probe::open).build().keyed(TRIGGER);
        text_field(&probe.text)
            .on_change(|| {})
            .on_blur(|probe: &mut Probe| probe.blurs += 1)
            .width(Length::px(200.0))
    }
    .gap(Space::SNUG)
    .padding(Space::SNUG)
    .fill();

    if probe.open {
        let rows: Vec<MenuItem> = if probe.long {
            (0..LONG)
                .map(|index| menu_item(format!("row {index}")))
                .collect()
        } else {
            vec![menu_item("コピー"), menu_item("貼り付け")]
        };
        stage = stage.push(
            menu()
                .items(rows)
                .on_activate(|probe: &mut Probe, index: usize| {
                    probe.open = false;
                    probe.chosen = Some(index);
                })
                .on_dismiss(|probe: &mut Probe| {
                    probe.open = false;
                    probe.dismissals += 1;
                })
                .build()
                .anchored(Anchor::below(TRIGGER).offset(0.0, 4.0)),
        );
    }
    stage
}

fn probe() -> (TypedUi<Probe>, Scene) {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(Probe::new(), probing, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    ui.render(&mut scene);
    (ui, scene)
}

fn click<S: State>(ui: &mut TypedUi<S>, at: Point, scene: &mut Scene) {
    ui.handle_event(Event::PointerMoved(at));
    ui.handle_event(Event::PointerPressed {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.handle_event(Event::PointerReleased {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    ui.render(scene);
}

fn trigger() -> Point {
    Point::new(40.0, 26.0)
}

#[test]
fn outside_press_dismisses_menu_only() {
    let (mut ui, mut scene) = probe();

    click(&mut ui, trigger(), &mut scene);
    let away = Point::new(VIEW.width - 8.0, VIEW.height - 8.0);
    click(&mut ui, away, &mut scene);

    assert_eq!(ui.state().dismissals, 1);
    assert_eq!(ui.state().chosen, None);
}
