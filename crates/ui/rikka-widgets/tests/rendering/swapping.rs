use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(120.0, 120.0);
const GLYPH: f32 = 24.0;
const FRAME: Duration = Duration::from_millis(16);
const SETTLED: Duration = Duration::from_secs(2);

#[derive(State)]
struct Toggle {
    shown: bool,
    done: bool,
}

fn toggle_view(toggle: &Toggle) -> Element {
    let symbol = match toggle.done {
        true => MaterialSymbol::CHECK,
        false => MaterialSymbol::CONTENT_COPY,
    };
    let glyph = toggle.shown.then(|| icon(symbol).extent(Length::px(GLYPH)));
    column_of(glyph).fill().build()
}

struct Stage {
    ui: TypedUi<Toggle>,
    scene: Scene,
    now: Instant,
}

impl Stage {
    fn new(shown: bool) -> Stage {
        let mut ui = TypedUi::new(Toggle { shown, done: false }, toggle_view, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        let mut stage = Stage {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
        };
        stage.frame(SETTLED);
        stage
    }

    fn frame(&mut self, by: Duration) -> Vec<f32> {
        self.now += by;
        self.ui.request_frame();
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.now));
        self.ui
            .dump()
            .lines()
            .filter_map(|line| line.trim().strip_prefix("· icon ["))
            .filter_map(|rect| rect.split_whitespace().nth(2))
            .filter_map(|size| size.split('x').nth(1)?.trim_end_matches(']').parse().ok())
            .collect()
    }
}

#[test]
fn swapped_glyph_pops_out_and_in() {
    let mut stage = Stage::new(true);
    stage.ui.update(|toggle| toggle.done = true);
    stage.frame(FRAME);
    let swapping = stage.frame(FRAME);
    assert_eq!(
        swapping.len(),
        2,
        "both glyphs drawn mid-swap: {swapping:?}"
    );
    assert!(
        swapping.iter().any(|side| *side < GLYPH - 0.5),
        "a glyph mid-swap is scaled: {swapping:?}"
    );
    assert_eq!(stage.frame(SETTLED), [GLYPH], "one full glyph once settled");
}

#[test]
fn new_glyph_shows_at_once() {
    let mut stage = Stage::new(false);
    stage.ui.update(|toggle| toggle.shown = true);
    assert_eq!(stage.frame(FRAME), [GLYPH], "a new glyph never pops in");
}
