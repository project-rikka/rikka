use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::*;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Recorded {
    Started,
    Loaded(u32),
}

#[derive(Default, State)]
struct Screen {
    log: Vec<Recorded>,
}

impl Screen {
    fn start(&mut self) {
        self.log.push(Recorded::Started);
        spawn_blocking(|| 7_u32, Screen::loaded);
    }

    fn loaded(&mut self, value: u32) {
        self.log.push(Recorded::Loaded(value));
    }
}

fn counted(screen: &Screen) -> impl View {
    text(format!("{} messages", screen.log.len()))
}

fn screen() -> TypedUi<Screen> {
    let mut ui = TypedUi::new(Screen::default(), counted, Theme::dark());
    ui.set_viewport(Size::new(200.0, 100.0), 1.0);
    ui.start(Screen::start);
    ui
}

#[test]
fn jobs_are_delivered_once() {
    let mut ui = screen();

    assert_eq!(ui.take_jobs().len(), 1);
    assert!(ui.take_jobs().is_empty(), "job delivered twice");
}
