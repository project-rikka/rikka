use std::time::{Duration, Instant};

use rikka_markdown::markdown;
use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(520.0, 420.0);
const SETTLED: Duration = Duration::from_secs(5);
#[derive(State)]
struct Reader {
    source: &'static str,
    followed: Vec<String>,
}

fn reading(reader: &Reader) -> impl View {
    scrollable(
        markdown(reader.source)
            .on_link(|reader: &mut Reader, target: String| reader.followed.push(target))
            .selectable("read")
            .base("/tmp"),
    )
    .grow(1.0)
}

fn read(source: &'static str, theme: Theme) -> (TypedUi<Reader>, Scene) {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(
        Reader {
            source,
            followed: Vec::new(),
        },
        reading,
        theme,
    );
    ui.set_viewport(VIEW, 1.0);
    let now = Instant::now();
    ui.render(Rendering::new(&mut scene).with_time(now));
    ui.render(Rendering::new(&mut scene).with_time(now + SETTLED));
    (ui, scene)
}

fn click(ui: &mut TypedUi<Reader>, at: Point) {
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
}

#[test]
fn link_only_document_reports_target() {
    let (mut ui, mut scene) = read("[go](target://somewhere)", Theme::dark());

    click(&mut ui, Point::new(6.0, 10.0));
    ui.render(&mut scene);

    assert_eq!(ui.state().followed, vec!["target://somewhere".to_owned()]);
}
