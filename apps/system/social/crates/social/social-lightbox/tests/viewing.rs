use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use rikka_image::{Image, Png};
use rikka_renderer::Scene;
use rikka_theme::Theme;
use rikka_types::{CursorShape, Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, Size};
use rikka_ui::*;
use social_lightbox::{Picture, lightbox};

const VIEW: Size = Size::new(800.0, 600.0);
const PICTURE: (u32, u32) = (2000, 1000);
const SHOTS: usize = 3;
const FRAMES: usize = 40;
const FRAME: Duration = Duration::from_millis(16);
const ON_PICTURE: Point = Point::new(400.0, 300.0);
const BESIDE_PICTURE: Point = Point::new(790.0, 595.0);
const NEXT_CHEVRON: Point = Point::new(768.0, 326.0);

#[derive(State)]
struct Viewing {
    at: usize,
    closed: bool,
}

fn png() -> Arc<[u8]> {
    static PNG: OnceLock<Arc<[u8]>> = OnceLock::new();
    Arc::clone(PNG.get_or_init(|| {
        let (width, height) = PICTURE;
        let pixels = [40, 90, 160, 255].repeat((width * height) as usize);
        let image = Image::from_rgba8(width, height, pixels).expect("the picture is well formed");
        Arc::from(image.encode(Png).expect("the picture encodes"))
    }))
}

fn view(viewing: &Viewing) -> impl View {
    lightbox(Picture::new("picture", Fetch::Ready(Arc::new(png()))))
        .album(viewing.at, SHOTS)
        .on_show(|viewing: &mut Viewing, at: usize| viewing.at = at)
        .on_close(|viewing: &mut Viewing| viewing.closed = true)
}

struct Harness {
    ui: TypedUi<Viewing>,
    scene: Scene,
    now: Instant,
}

impl Harness {
    fn opened(at: usize) -> Harness {
        let mut ui = TypedUi::new(Viewing { at, closed: false }, view, Theme::dark());
        ui.set_viewport(VIEW, 1.0);
        let mut harness = Harness {
            ui,
            scene: Scene::new(),
            now: Instant::now(),
        };
        harness.settle();
        harness
    }

    fn settle(&mut self) {
        for _ in 0..FRAMES {
            for job in self.ui.take_jobs() {
                if let Job::Start {
                    id,
                    work: Work::Blocking(work),
                    ..
                } = job
                {
                    self.ui.complete_job(JobResult {
                        job: id,
                        output: Some(work()),
                    });
                }
            }
            self.now += FRAME;
            self.ui
                .render(Rendering::new(&mut self.scene).with_time(self.now));
        }
    }

    fn click(&mut self, position: Point) {
        let modifiers = Modifiers::NONE;
        let button = PointerButton::Primary;
        self.ui.handle_event(Event::PointerMoved(position));
        self.ui.handle_event(Event::PointerPressed {
            position,
            button,
            modifiers,
        });
        self.ui.handle_event(Event::PointerReleased {
            position,
            button,
            modifiers,
        });
        self.settle();
    }

    fn press(&mut self, key: Key) {
        self.ui.handle_event(Event::KeyPressed {
            key,
            code: KeyCode::UNKNOWN,
            location: KeyLocation::Standard,
            modifiers: Modifiers::NONE,
        });
        self.settle();
    }

    fn hover(&mut self, position: Point) -> CursorShape {
        self.ui.handle_event(Event::PointerMoved(position));
        self.settle();
        self.ui.cursor()
    }
}

#[test]
fn only_a_click_beside_the_picture_closes() {
    let cases = [
        ("click beside the picture", vec![BESIDE_PICTURE], true),
        ("click on the picture", vec![ON_PICTURE], false),
        (
            "double click on the picture",
            vec![ON_PICTURE, ON_PICTURE],
            false,
        ),
    ];
    for (case, clicks, closed) in cases {
        let mut harness = Harness::opened(0);
        for at in clicks {
            harness.click(at);
        }
        assert_eq!(harness.ui.state().closed, closed, "{case}");
    }
}

#[test]
fn double_click_zooms_and_double_click_again_fits() {
    let mut harness = Harness::opened(0);
    assert_ne!(harness.hover(ON_PICTURE), CursorShape::Grab, "fitted");
    harness.click(ON_PICTURE);
    harness.click(ON_PICTURE);
    assert_eq!(harness.hover(ON_PICTURE), CursorShape::Grab, "zoomed");
    harness.click(ON_PICTURE);
    harness.click(ON_PICTURE);
    assert_ne!(harness.hover(ON_PICTURE), CursorShape::Grab, "fitted again");
    assert!(!harness.ui.state().closed);
}

#[test]
fn bars_return_after_turning_away_from_a_zoomed_picture() {
    let mut harness = Harness::opened(0);
    harness.click(ON_PICTURE);
    harness.click(ON_PICTURE);
    harness.press(Key::PageDown);
    harness.press(Key::PageUp);
    harness.click(NEXT_CHEVRON);
    assert_eq!(harness.ui.state().at, 1);
    assert!(!harness.ui.state().closed);
}

#[test]
fn keys_turn_within_the_album_and_escape_closes() {
    let cases: [(&str, usize, &[Key], usize, bool); 6] = [
        ("right turns forward", 0, &[Key::ArrowRight], 1, false),
        ("left turns back", 1, &[Key::ArrowLeft], 0, false),
        ("left stops at the first", 0, &[Key::ArrowLeft], 0, false),
        ("right stops at the last", 2, &[Key::ArrowRight], 2, false),
        ("end goes to the last", 0, &[Key::End], 2, false),
        ("escape closes", 1, &[Key::Escape], 1, true),
    ];
    for (case, from, keys, at, closed) in cases {
        let mut harness = Harness::opened(from);
        for key in keys {
            harness.press(*key);
        }
        assert_eq!(harness.ui.state().at, at, "{case}");
        assert_eq!(harness.ui.state().closed, closed, "{case}");
    }
}
