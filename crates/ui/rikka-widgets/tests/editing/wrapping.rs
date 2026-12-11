use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::*;
use rikka_widgets::*;

const VIEW: Size = Size::new(320.0, 240.0);
const FRAME: Duration = Duration::from_millis(16);
const COUNTED_WITHIN: Duration = Duration::from_secs(20);
const RESTING_FRAMES: usize = 8;
const LINES: usize = 900;

#[derive(State)]
struct Sheet {
    document: TextDocument,
    #[untracked]
    place: Place,
}

fn sheet_view(sheet: &Sheet) -> Element {
    text_editor(&sheet.document)
        .wrap(true)
        .place(&sheet.place)
        .grow(1.0)
        .build()
}

fn line(at: usize) -> String {
    match at % 5 {
        0 => format!("{at} {}", "wrapping words go on and on ".repeat(at % 7 + 1)),
        _ => format!("{at} short"),
    }
}

fn text_of(lines: impl Iterator<Item = String>) -> String {
    lines.collect::<Vec<_>>().join("\n")
}

struct Stage {
    ui: TypedUi<Sheet>,
    scene: Scene,
    clock: Instant,
}

impl Stage {
    fn open(text: &str) -> Stage {
        let document = TextDocument::new(text);
        document.place_caret(0, false);
        let mut ui = TypedUi::new(
            Sheet {
                document,
                place: Place::new(),
            },
            sheet_view,
            Theme::dark(),
        );
        ui.set_viewport(VIEW, 1.0);
        let mut stage = Stage {
            ui,
            scene: Scene::new(),
            clock: Instant::now(),
        };
        stage.frame();
        stage
    }

    fn frame(&mut self) {
        self.clock += FRAME;
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.clock));
    }

    fn deepest(&mut self) -> f32 {
        let started = Instant::now();
        let mut last = f32::NAN;
        let mut resting = 0;
        while resting < RESTING_FRAMES {
            assert!(started.elapsed() < COUNTED_WITHIN, "rows never settled");
            self.ui.state().place.end();
            self.frame();
            std::thread::sleep(Duration::from_millis(5));
            let offset = self.ui.state().place.get().offset;
            resting = match offset == last {
                true => resting + 1,
                false => 0,
            };
            last = offset;
        }
        last
    }
}

#[test]
fn rows_after_several_edits_in_one_frame_settle_to_a_fresh_count() {
    let mut stage = Stage::open(&text_of((0..LINES).map(line)));
    stage.deepest();

    let document = stage.ui.state().document.clone();
    let text = document.text();
    let late = text.find("700 ").expect("line 700");
    document.replace(
        late..late,
        "one more wrapping line goes in here and wraps again\n",
    );
    let early = text.find("12 ").expect("line 12");
    document.replace(early..early + 2, "");
    document.replace(0..0, "first\nsecond\n");
    let edited = stage.deepest();

    let mut fresh = Stage::open(&document.text());
    assert_eq!(edited, fresh.deepest());
}
