mod allocations;
mod fixture;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use paint_document::{Document, Edit, Layer, LayerId, Placement};
use rikka_image_edit::{BrightnessContrast, Imaging, Recipe};
use rikka_parallel::Threads;
use rikka_psd_render::Renderer;

use crate::allocations::{Counting, allocated};
use crate::fixture::Fixture;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const SECTIONS: [&str; 4] = ["edits", "undo", "preview", "render"];

const UNDO_STEPS: usize = 20;

struct Options {
    fixture: Fixture,
    samples: usize,
    sections: Vec<String>,
}

impl Options {
    fn parse() -> Options {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let value = |name: &str| {
            arguments
                .iter()
                .find_map(|argument| argument.strip_prefix(&format!("--{name}=")))
        };
        let (width, height) = value("size")
            .and_then(|size| size.split_once('x'))
            .map(|(width, height)| {
                (
                    width.parse().expect("a width"),
                    height.parse().expect("a height"),
                )
            })
            .unwrap_or((4000, 3000));
        let sections: Vec<String> = arguments
            .iter()
            .filter(|argument| !argument.starts_with("--"))
            .cloned()
            .collect();
        Options {
            fixture: Fixture {
                layers: value("layers").map_or(50, |layers| layers.parse().expect("a count")),
                width,
                height,
            },
            samples: value("samples").map_or(7, |samples| samples.parse().expect("a count")),
            sections: match sections.is_empty() {
                true => SECTIONS.map(String::from).to_vec(),
                false => sections,
            },
        }
    }

    fn runs(&self, section: &str) -> bool {
        self.sections
            .iter()
            .any(|wanted| section.contains(wanted.as_str()))
    }
}

#[derive(Clone, Copy)]
struct Sample {
    time: Duration,
    bytes: u64,
}

fn sampled<T>(run: impl FnOnce() -> T) -> (T, Sample) {
    let bytes = allocated();
    let start = Instant::now();
    let result = run();
    let time = start.elapsed();
    (
        result,
        Sample {
            time,
            bytes: allocated() - bytes,
        },
    )
}

fn report(name: &str, mut samples: Vec<Sample>) {
    let middle = samples.len() / 2;
    samples.sort_by_key(|sample| sample.time);
    let time = samples[middle].time;
    samples.sort_by_key(|sample| sample.bytes);
    let bytes = samples[middle].bytes;
    println!(
        "{name:<34} median {:>10.2} ms  allocated {:>10.1} MB  ({} samples)",
        time.as_secs_f64() * 1e3,
        bytes as f64 / 1e6,
        samples.len()
    );
}

fn main() {
    let options = Options::parse();
    let fixture = options.fixture;
    println!(
        "fixture: {} layers of {}x{}",
        fixture.layers, fixture.width, fixture.height
    );
    let started = Instant::now();
    let psd = fixture.document();
    let bytes = psd.to_bytes().expect("the fixture writes");
    let path = scratch_path();
    std::fs::write(&path, &bytes).expect("the fixture is saved");
    println!(
        "fixture written: {:.1} MB in {:.1} s",
        bytes.len() as f64 / 1e6,
        started.elapsed().as_secs_f64()
    );
    drop(bytes);
    let imaging = Imaging::headless().expect("a Vulkan 1.3 device that can compute");
    let middle = format!("Layer {}", fixture.layers / 2);
    if options.runs("edits") {
        let mut document = Document::open(&path, &imaging).expect("the fixture opens");
        edits(&mut document, &middle, options.samples);
    }
    if options.runs("undo") {
        let mut document = Document::open(&path, &imaging).expect("the fixture opens");
        undo(&mut document, &middle);
    }
    if options.runs("preview") {
        let mut document = Document::open(&path, &imaging).expect("the fixture opens");
        let top = format!("Layer {}", fixture.layers - 1);
        for name in [String::from("Layer 1"), middle, top] {
            preview(&mut document, &name, options.samples);
        }
    }
    if options.runs("render") {
        render(&psd, options.samples.min(3));
    }
    let _ = std::fs::remove_file(&path);
}

fn scratch_path() -> PathBuf {
    std::env::temp_dir().join(format!("rikka-paint-bench-{}.psd", std::process::id()))
}

fn layer_named(document: &Document, name: &str) -> LayerId {
    fn find(layers: &[Layer], name: &str) -> Option<LayerId> {
        layers.iter().find_map(|layer| match layer.name == name {
            true => Some(layer.id),
            false => find(&layer.children, name),
        })
    }
    find(&document.layers(), name).unwrap_or_else(|| panic!("no layer named {name}"))
}

fn edits(document: &mut Document, name: &str, samples: usize) {
    let layer = layer_named(document, name);
    let cases = [
        (
            "new layer",
            Edit::NewLayer {
                above: layer,
                name: String::from("New"),
            },
        ),
        (
            "move layer",
            Edit::MoveLayer {
                layer,
                to: Placement::Forward,
            },
        ),
        ("delete layer", Edit::DeleteLayer { layer }),
        ("merge down", Edit::MergeDown { layer }),
    ];
    for (name, edit) in cases {
        let mut timed = Vec::with_capacity(samples);
        for _ in 0..samples {
            let (change, sample) = sampled(|| document.apply(&edit));
            change.expect("the edit applies");
            timed.push(sample);
            document.apply(&Edit::Undo).expect("the edit undoes");
        }
        report(&format!("edits: {name}"), timed);
    }
}

fn undo(document: &mut Document, name: &str) {
    for step in 0..UNDO_STEPS {
        let to = match step % 2 {
            0 => Placement::Forward,
            _ => Placement::Backward,
        };
        let layer = layer_named(document, name);
        document
            .apply(&Edit::MoveLayer { layer, to })
            .expect("the move applies");
    }
    let retained = document.history().current();
    println!("undo: {retained} of {UNDO_STEPS} moves retained in history");
    let mut steps = Vec::with_capacity(retained);
    while document.history().can_undo() {
        let (change, sample) = sampled(|| document.apply(&Edit::Undo));
        change.expect("the step undoes");
        steps.push(sample);
    }
    let total: Duration = steps.iter().map(|sample| sample.time).sum();
    let bytes: u64 = steps.iter().map(|sample| sample.bytes).sum();
    println!(
        "undo: {} steps took {:.2} ms and allocated {:.1} MB in all",
        steps.len(),
        total.as_secs_f64() * 1e3,
        bytes as f64 / 1e6
    );
    report("undo: one step", steps);
}

fn preview(document: &mut Document, name: &str, samples: usize) {
    let layer = layer_named(document, name);
    let recipe = |tick: usize| Recipe::new().then(BrightnessContrast::new(tick as f32 * 3.0, 0.0));
    let (tiles, first) = sampled(|| document.preview(layer, &recipe(1), 1.0));
    tiles.expect("the preview renders");
    report(&format!("preview {name}: first tick"), vec![first]);
    let mut ticks = Vec::with_capacity(samples);
    for tick in 0..samples {
        let (tiles, sample) = sampled(|| document.preview(layer, &recipe(tick + 2), 1.0));
        tiles.expect("the preview renders");
        ticks.push(sample);
    }
    report(&format!("preview {name}: tick"), ticks);
    document.end_preview();
}

fn digest(image: &rikka_psd::RgbaImage) -> u64 {
    image
        .pixels
        .iter()
        .flatten()
        .fold(0xcbf2_9ce4_8422_2325, |hash, value| {
            (hash ^ u64::from(value.to_bits())).wrapping_mul(0x0100_0000_01b3)
        })
}

fn render(psd: &rikka_psd::Document, samples: usize) {
    let mut timed = Vec::with_capacity(samples);
    let mut digests = Vec::with_capacity(samples);
    for _ in 0..samples {
        let (image, sample) = sampled(|| rikka_psd_render::render_rgba(psd));
        digests.push(digest(&image.expect("the fixture renders")));
        timed.push(sample);
    }
    report("render: render_rgba", timed);
    println!("render: digest {:016x}", digests[0]);
    let mut alone = Vec::with_capacity(samples);
    for _ in 0..samples {
        let renderer = Renderer::new(psd).threads(Threads::ONE);
        let (image, sample) = sampled(|| renderer.render().map(|raster| renderer.to_rgba(&raster)));
        image.expect("the fixture renders");
        alone.push(sample);
    }
    report("render: one thread", alone);
}
