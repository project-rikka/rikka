use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tracing::span::{Attributes, Id, Record};
use tracing::{Metadata, Subscriber};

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

const NESTED_ROW: usize = 50;

#[derive(Clone, Copy, Debug)]
enum Case {
    AnchorRebuild,
    PlainRebuild,
    NestedRebuild,
    ImageArrivals,
    HitGrid,
    HitGridFramed,
}

impl Case {
    const ALL: [Case; 6] = [
        Case::AnchorRebuild,
        Case::PlainRebuild,
        Case::NestedRebuild,
        Case::ImageArrivals,
        Case::HitGrid,
        Case::HitGridFramed,
    ];

    fn name(self) -> &'static str {
        match self {
            Case::AnchorRebuild => "anchor-rebuild",
            Case::PlainRebuild => "plain-rebuild",
            Case::NestedRebuild => "nested-rebuild",
            Case::ImageArrivals => "image-arrivals",
            Case::HitGrid => "hit-grid",
            Case::HitGridFramed => "hit-grid-framed",
        }
    }

    fn sizes(self) -> &'static [usize] {
        match self {
            Case::AnchorRebuild | Case::PlainRebuild | Case::NestedRebuild => &ROW_COUNTS,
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

#[derive(Clone, Copy, PartialEq)]
enum Rebuilt {
    Top,
    Anchored,
    Nested,
}

fn row(index: usize, rebuilt: Rebuilt) -> Element {
    let mut cells: Vec<Element> = (0..3)
        .map(|cell| {
            tile(Element::empty(), shade(index + cell))
                .size(4.0, 4.0)
                .any()
        })
        .collect();
    if rebuilt == Rebuilt::Nested && index == NESTED_ROW {
        cells.push(Rebuilder.any());
    }
    tile(row_of(cells), shade(index))
        .height(ROW_HEIGHT)
        .fill_width()
        .any()
}

fn rows(size: usize, rebuilt: Rebuilt) -> Element {
    let target = tile(Element::empty(), shade(0))
        .size(40.0, 10.0)
        .build()
        .keyed(TARGET);
    let mut children: Vec<Element> = vec![target];
    if rebuilt != Rebuilt::Nested {
        children.push(Rebuilder.any());
    }
    children.extend((0..size).map(|index| row(index, rebuilt)));
    if rebuilt == Rebuilt::Anchored {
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
        Case::AnchorRebuild => rows(shown.size, Rebuilt::Anchored),
        Case::PlainRebuild => rows(shown.size, Rebuilt::Top),
        Case::NestedRebuild => rows(shown.size, Rebuilt::Nested),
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
            Case::AnchorRebuild | Case::PlainRebuild | Case::NestedRebuild => {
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

static PHASE_LOG: Mutex<PhaseLog> = Mutex::new(PhaseLog {
    names: Vec::new(),
    open: Vec::new(),
    totals: Vec::new(),
});

struct PhaseLog {
    names: Vec<&'static str>,
    open: Vec<(usize, Instant)>,
    totals: Vec<Duration>,
}

impl PhaseLog {
    fn take(&mut self) -> Vec<(&'static str, Duration)> {
        self.names
            .iter()
            .copied()
            .zip(self.totals.iter_mut().map(std::mem::take))
            .collect()
    }
}

struct Phases;

impl Subscriber for Phases {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, attributes: &Attributes<'_>) -> Id {
        let name = attributes.metadata().name();
        let mut log = PHASE_LOG.lock().expect("phase log");
        let index = match log.names.iter().position(|known| *known == name) {
            Some(index) => index,
            None => {
                log.names.push(name);
                log.totals.push(Duration::ZERO);
                log.names.len() - 1
            }
        };
        Id::from_u64(index as u64 + 1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, _: &tracing::Event<'_>) {}

    fn enter(&self, span: &Id) {
        let mut log = PHASE_LOG.lock().expect("phase log");
        log.open
            .push((span.into_u64() as usize - 1, Instant::now()));
    }

    fn exit(&self, _: &Id) {
        let mut log = PHASE_LOG.lock().expect("phase log");
        if let Some((index, entered)) = log.open.pop() {
            log.totals[index] += entered.elapsed();
        }
    }
}

#[derive(Default)]
struct PhaseSamples {
    samples: Vec<(&'static str, Vec<Duration>)>,
}

impl PhaseSamples {
    fn record(&mut self, frame: Vec<(&'static str, Duration)>) {
        for (name, took) in frame {
            match self.samples.iter_mut().find(|(known, _)| *known == name) {
                Some((_, samples)) => samples.push(took),
                None => self.samples.push((name, vec![took])),
            }
        }
    }

    fn print(mut self, case: Case, size: usize) {
        let mut medians: Vec<(&'static str, f64)> = self
            .samples
            .iter_mut()
            .map(|(name, samples)| (*name, median(samples)))
            .filter(|(_, micros)| *micros > 0.0)
            .collect();
        medians.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, micros) in medians {
            println!("|   {} {size} · {name} | | {micros:.1} | |", case.name());
        }
    }
}

fn run(
    case: Case,
    size: usize,
    frames: usize,
    textures: &[TextureId],
    phases: Option<&mut PhaseSamples>,
) -> Vec<Duration> {
    let mut bench = Bench::open(case, size);
    let mut timings = Vec::with_capacity(frames);
    let mut phases = phases;
    for at in 0..WARM_FRAMES + frames {
        PHASE_LOG.lock().expect("phase log").take();
        let took = bench.step(case, size, at, textures);
        if at >= WARM_FRAMES {
            timings.push(took);
            if let Some(phases) = phases.as_deref_mut() {
                phases.record(PHASE_LOG.lock().expect("phase log").take());
            }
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
    let phased = std::env::args().any(|argument| argument == "--phases");
    if phased {
        tracing::subscriber::set_global_default(Phases).expect("phase subscriber");
    }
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
            let mut phases = phased.then(PhaseSamples::default);
            let mut timings = run(case, size, frames, &textures, phases.as_mut());
            println!(
                "| {} | {size} | {:.1} | {:.1} |",
                case.name(),
                median(&mut timings),
                percentile_90(&mut timings),
            );
            if let Some(phases) = phases {
                phases.print(case, size);
            }
        }
    }
    for texture in textures {
        renderer.textures().destroy(texture);
    }
}
