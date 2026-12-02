use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{CursorShape, Modifiers, Point, PointerButton, ResizeEdge, Size};
use rikka_ui::*;
use rikka_widgets::{column, *};

const VIEW: Size = Size::new(400.0, 300.0);

const BUTTON: f32 = 46.0;
const CAPTION_Y: f32 = 16.0;

fn caption_button(index: f32) -> Point {
    Point::new(VIEW.width - BUTTON * (index + 0.5), CAPTION_Y)
}

#[derive(State)]
struct Frame {
    chrome: WindowChrome,
    pressed: usize,
}

fn framed(frame: &Frame) -> impl View {
    let content = column! {
        button("保存").on_press(|frame: &mut Frame| frame.pressed += 1).fill()
    }
    .fill();
    window_frame(content).chrome(frame.chrome.clone())
}

fn frame(chrome: WindowChrome) -> (TypedUi<Frame>, Scene) {
    let mut scene = Scene::new();
    let mut ui = TypedUi::new(Frame { chrome, pressed: 0 }, framed, Theme::dark());
    ui.set_viewport(VIEW, 1.0);
    ui.render(&mut scene);
    (ui, scene)
}

fn press(ui: &mut Ui, at: Point) {
    ui.handle_event(Event::PointerMoved(at));
    ui.handle_event(Event::PointerPressed {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
}

fn release(ui: &mut Ui, at: Point) {
    ui.handle_event(Event::PointerReleased {
        position: at,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
}

fn click(ui: &mut Ui, at: Point) {
    press(ui, at);
    release(ui, at);
}

#[test]
fn caption_buttons_send_window_requests() {
    let (mut ui, ..) = frame(WindowChrome::new("設定"));

    click(&mut ui, caption_button(0.0));
    assert_eq!(ui.take_window_requests(), [WindowRequest::AskToClose]);

    click(&mut ui, caption_button(1.0));
    assert_eq!(ui.take_window_requests(), [WindowRequest::ToggleMaximize]);

    click(&mut ui, caption_button(2.0));
    assert_eq!(ui.take_window_requests(), [WindowRequest::Minimize]);
}

#[test]
fn border_sets_resize_cursor_and_starts_resize() {
    let (mut ui, ..) = frame(WindowChrome::new("設定"));

    ui.handle_event(Event::PointerMoved(Point::new(2.0, 150.0)));
    assert_eq!(ui.cursor(), CursorShape::Resize(ResizeEdge::Left));

    ui.handle_event(Event::PointerPressed {
        position: Point::new(2.0, 150.0),
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    });
    assert_eq!(
        ui.take_window_requests(),
        [WindowRequest::Resize(ResizeEdge::Left)]
    );

    ui.handle_event(Event::PointerMoved(Point::new(200.0, 150.0)));
    assert_eq!(ui.cursor(), CursorShape::Default);
    ui.handle_event(Event::PointerLeft);
    assert_eq!(ui.cursor(), CursorShape::Default);
}
