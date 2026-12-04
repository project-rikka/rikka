use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rikka_gpu::Pixels;
use rikka_renderer::{Renderer, Scene, SceneFrame, TextureId};
use rikka_theme::Theme;
use rikka_ui::{
    Anchor, Color, Element, Event, ImageSource, PaintCtx, Point, Rendering, Size, SourceKey, State,
    Styled, TextureResolver, TypedUi, View, Widget,
};
use rikka_widgets::{column_of, image, row_of};
use ui_rikka_views::tile;
use ui_scene::{FRAME_INTERVAL, WINDOW_HEIGHT, WINDOW_WIDTH};

const WARM_FRAMES: usize = 20;

const BENCH_FRAMES: usize = 200;

const SMOKE_FRAMES: usize = 3;

const ROW_COUNTS: [usize; 3] = [500, 2_000, 5_000];

const CELL_COUNTS: [usize; 3] = [1_000, 3_000, 6_000];

const IMAGE_COUNTS: [usize; 2] = [1_000, 3_000];

const ARRIVALS_PER_FRAME: usize = 4;

const IMAGE_TEXTURES: usize = 64;

const ROW_HEIGHT: f32 = 6.0;

const CELL_SIDE: f32 = 8.0;

const IMAGE_SIDE: f32 = 12.0;

const TARGET: &str = "target";

#[derive(Clone, Copy, Debug)]
enum Case {
    AnchorRebuild,
    PlainRebuild,
    ImageArrivals,
    HitGrid,
    HitGridFramed,
}

impl Case {
    const ALL: [Case; 5] = [
        Case::AnchorRebuild,
        Case::PlainRebuild,
        Case::ImageArrivals,
        Case::HitGrid,
        Case::HitGridFramed,
    ];

    fn name(self) -> &'static str {
        match self {
            Case::AnchorRebuild => "anchor-rebuild",
            Case::PlainRebuild => "plain-rebuild",
            Case::ImageArrivals => "image-arrivals",
            Case::HitGrid => "hit-grid",
            Case::HitGridFramed => "hit-grid-framed",
        }
    }

    fn sizes(self) -> &'static [usize] {
        match self {
            Case::AnchorRebuild | Case::PlainRebuild => &ROW_COUNTS,
            Case::ImageArrivals => &IMAGE_COUNTS,
            Case::HitGrid | Case::HitGridFramed => &CELL_COUNTS,
        }
    }
}

#[derive(State)]
struct Shown {
    case: Case,
    size: usize,
}

struct Rebuilder;

impl Widget for Rebuilder {
    type State = ();

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        ctx.request_frame();
        ctx.request_build();
    }

    fn same(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Rebuilder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Rebuilder").finish()
    }
}

impl View for Rebuilder {
    fn build(self) -> Element {
        Element::new(self)
    }
}

fn shade(index: usize) -> Color {
    Color::rgb((index % 200) as f32 / 255.0, 0.4, 0.6)
}

fn rows(size: usize, anchored: bool) -> Element {
    let rows = (0..size).map(|index| {
        tile(
            row_of((0..3).map(|cell| tile(Element::empty(), shade(index + cell)).size(4.0, 4.0))),
            shade(index),
        )
        .height(ROW_HEIGHT)
        .fill_width()
        .any()
    });
    let target = tile(Element::empty(), shade(0))
        .size(40.0, 10.0)
        .build()
        .keyed(TARGET);
    let mut children: Vec<Element> = vec![target, Rebuilder.any()];
    children.extend(rows);
    if anchored {
        children.push(
            tile(Element::empty(), shade(1))
                .size(120.0, 60.0)
                .build()
                .anchored(Anchor::below(TARGET)),
        );
    }
    column_of(children).fill().any()
}

fn image_path(index: usize) -> PathBuf {
    PathBuf::from(format!("/bench/picture-{index}.png"))
}

fn images(size: usize) -> Element {
    row_of((0..size).map(|index| {
        image(ImageSource::file(image_path(index)))
            .size(IMAGE_SIDE, IMAGE_SIDE)
            .any()
    }))
    .wrap_items()
    .fill()
    .any()
}

fn cells(size: usize, animated: bool) -> Element {
    let grid = row_of(
        (0..size).map(|index| tile(Element::empty(), shade(index)).size(CELL_SIDE, CELL_SIDE)),
    )
    .wrap_items()
    .fill()
    .any();
    match animated {
        true => column_of([Rebuilder.any(), grid]).fill().any(),
        false => grid,
    }
}

fn shown(shown: &Shown) -> Element {
    match shown.case {
        Case::AnchorRebuild => rows(shown.size, true),
        Case::PlainRebuild => rows(shown.size, false),
        Case::ImageArrivals => images(shown.size),
        Case::HitGrid => cells(shown.size, false),
        Case::HitGridFramed => cells(shown.size, true),
    }
}

#[derive(Default)]
struct Arrivals {
    arrived: HashMap<SourceKey, TextureId>,
}

impl TextureResolver for Arrivals {
    fn resolve(&mut self, source: &ImageSource) -> Option<TextureId> {
        self.arrived.get(&source.key()).copied()
    }
}

struct Bench {
    ui: TypedUi<Shown>,
    scene: Scene,
    frame: SceneFrame,
    now: Instant,
    arrivals: Arrivals,
}

impl Bench {
    fn open(case: Case, size: usize) -> Bench {
        let mut ui = TypedUi::new(Shown { case, size }, shown, Theme::dark());
        ui.set_viewport(Size::new(WINDOW_WIDTH, WINDOW_HEIGHT), 1.0);
        let mut bench = Bench {
            ui,
            scene: Scene::new(),
            frame: SceneFrame::default(),
            now: Instant::now(),
            arrivals: Arrivals::default(),
        };
        bench.render();
        bench
    }

    fn render(&mut self) {
        self.now += FRAME_INTERVAL;
        self.ui.render(
            Rendering::new(&mut self.scene)
                .with_time(self.now)
                .resolving(&mut self.arrivals),
        );
        self.scene.take_frame(&mut self.frame);
    }

    fn step(&mut self, case: Case, size: usize, at: usize, textures: &[TextureId]) -> Duration {
        match case {
            Case::AnchorRebuild | Case::PlainRebuild => {
                let started = Instant::now();
                self.render();
                started.elapsed()
            }
            Case::ImageArrivals => {
                let settled: Vec<SourceKey> = (0..ARRIVALS_PER_FRAME)
                    .map(|offset| {
                        let index = (at * ARRIVALS_PER_FRAME + offset) % size;
                        let key = ImageSource::file(image_path(index)).key();
                        self.arrivals
                            .arrived
                            .insert(key.clone(), textures[index % textures.len()]);
                        key
                    })
                    .collect();
                let started = Instant::now();
                self.ui.images_arrived(&settled, false);
                self.render();
                started.elapsed()
            }
            Case::HitGrid | Case::HitGridFramed => {
                let columns = (WINDOW_WIDTH / CELL_SIDE) as usize;
                let lines = size.div_ceil(columns);
                let point = Point::new(
                    ((at * 37) % columns) as f32 * CELL_SIDE + CELL_SIDE / 2.0,
                    ((at * 53) % lines) as f32 * CELL_SIDE + CELL_SIDE / 2.0,
                );
                let started = Instant::now();
                self.ui.handle_event(Event::PointerMoved(point));
                if matches!(case, Case::HitGridFramed) {
                    self.render();
                }
                started.elapsed()
            }
        }
    }
}

fn textures(renderer: &mut Renderer) -> Vec<TextureId> {
    let textures = renderer.textures();
    (0..IMAGE_TEXTURES)
        .map(|index| {
            let shade = (index * 4) as u8;
            textures
                .create(Pixels::premultiplied(4, 4, vec![shade; 64]))
                .expect("texture upload")
        })
        .collect()
}

fn run(case: Case, size: usize, frames: usize, textures: &[TextureId]) -> Vec<Duration> {
    let mut bench = Bench::open(case, size);
    let mut timings = Vec::with_capacity(frames);
    for at in 0..WARM_FRAMES + frames {
        let took = bench.step(case, size, at, textures);
        if at >= WARM_FRAMES {
            timings.push(took);
        }
    }
    timings
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e6
}

fn median(timings: &mut [Duration]) -> f64 {
    timings.sort_unstable();
    micros(timings[timings.len() / 2])
}

fn percentile_90(timings: &mut [Duration]) -> f64 {
    timings.sort_unstable();
    micros(timings[(timings.len() * 9 / 10).min(timings.len() - 1)])
}

fn main() {
    let benching = std::env::args().any(|argument| argument == "--bench");
    let frames = std::env::args()
        .find_map(|argument| argument.strip_prefix("--frames=")?.parse().ok())
        .unwrap_or(match benching {
            true => BENCH_FRAMES,
            false => SMOKE_FRAMES,
        });
    let filters: Vec<String> = std::env::args()
        .skip(1)
        .filter(|argument| !argument.starts_with("--"))
        .collect();
    let mut renderer = Renderer::new(
        &rikka_gpu::Gpu::builder()
            .app_name("ui-runtime-bench")
            .build()
            .expect("Vulkan 1.3 device"),
    )
    .expect("Vulkan 1.3 device");
    let textures = textures(&mut renderer);
    println!("| case | size | p50 µs | p90 µs |");
    println!("|---|---:|---:|---:|");
    for case in Case::ALL {
        if !filters.is_empty() && !filters.iter().any(|name| case.name().contains(name)) {
            continue;
        }
        for &size in case.sizes() {
            let mut timings = run(case, size, frames, &textures);
            println!(
                "| {} | {size} | {:.1} | {:.1} |",
                case.name(),
                median(&mut timings),
                percentile_90(&mut timings),
            );
        }
    }
    for texture in textures {
        renderer.textures().destroy(texture);
    }
}
