use std::time::{Duration, Instant};

use rikka_gpu::Pixels;
use rikka_renderer::{LayerId, Node, NodeId, Preparer, Renderer, Scene, SceneFrame, TextureId};
use rikka_types::{Color, Rect};

const SIZES: [usize; 3] = [2_000, 10_000, 30_000];

const WARM_FRAMES: usize = 20;

const BENCH_FRAMES: usize = 200;

const SMOKE_FRAMES: usize = 3;

const FADING_LAYERS: usize = 8;

const LAYER_MEMBERS: usize = 16;

const ROW_NODES: usize = 3;

const ROWS_PER_FRAME: usize = 6;

const CHURN_PER_FRAME: usize = 16;

const SHARED_REMOVED_SHARE: usize = 20;

const IMAGE_TEXTURES: usize = 64;

const COLUMNS: usize = 100;

#[derive(Clone, Copy, Debug)]
enum Case {
    Fades,
    FadeStagger,
    FadeRelayer,
    Scrolling,
    Churn,
    SharedTexture,
    ImagesBlink,
}

impl Case {
    const ALL: [Case; 7] = [
        Case::Fades,
        Case::FadeStagger,
        Case::FadeRelayer,
        Case::Scrolling,
        Case::Churn,
        Case::SharedTexture,
        Case::ImagesBlink,
    ];

    fn name(self) -> &'static str {
        match self {
            Case::Fades => "fades",
            Case::FadeStagger => "fade-stagger",
            Case::FadeRelayer => "fade-relayer",
            Case::Scrolling => "scrolling-layered",
            Case::Churn => "churn-flat",
            Case::SharedTexture => "shared-texture-removal",
            Case::ImagesBlink => "images-blink",
        }
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

fn cell(index: usize) -> Rect {
    let column = index % COLUMNS;
    let row = (index / COLUMNS) % 80;
    Rect::new(column as f32 * 25.0, row as f32 * 17.0, 22.0, 14.0)
}

fn tile(index: usize) -> Node {
    let shade = (index % 200) as f32 / 255.0;
    match index % 2 {
        0 => Node::rect(cell(index)),
        _ => Node::rounded_rect(cell(index), 4.0),
    }
    .fill(Color::rgb(shade, 0.4, 0.6))
}

struct Workload {
    case: Case,
    size: usize,
    random: Random,
    live: Vec<NodeId>,
    layers: Vec<LayerId>,
    groups: Vec<(Vec<NodeId>, Option<LayerId>)>,
    textures: Vec<TextureId>,
    next_row: usize,
    blink: Option<NodeId>,
}

impl Workload {
    fn new(case: Case, size: usize, textures: Vec<TextureId>) -> Workload {
        Workload {
            case,
            size,
            random: Random(0x9E37_79B9_7F4A_7C15 ^ size as u64),
            live: Vec::with_capacity(size),
            layers: Vec::new(),
            groups: Vec::new(),
            textures,
            next_row: 0,
            blink: None,
        }
    }

    fn build(&mut self, scene: &mut Scene) {
        match self.case {
            Case::Fades | Case::FadeStagger => {
                for index in 0..self.size - FADING_LAYERS * LAYER_MEMBERS {
                    self.live
                        .push(scene.insert(tile(index).order(index as u64 * 2)));
                }
                for layer_at in 0..FADING_LAYERS {
                    let layer = scene.create_layer();
                    scene.set_layer(layer, None, 0.5);
                    let label = (layer_at * self.size / FADING_LAYERS) as u64 * 2 + 1;
                    for member in 0..LAYER_MEMBERS {
                        let index = layer_at * LAYER_MEMBERS + member;
                        scene.insert(tile(index).order(label).layer(layer));
                    }
                    self.layers.push(layer);
                }
            }
            Case::FadeRelayer => {
                for index in 0..self.size {
                    self.live
                        .push(scene.insert(tile(index).order(index as u64 * 2)));
                }
                self.groups = (0..FADING_LAYERS)
                    .map(|group| {
                        let first = group * self.size / FADING_LAYERS;
                        (self.live[first..first + LAYER_MEMBERS].to_vec(), None)
                    })
                    .collect();
            }
            Case::Scrolling => {
                let layer = scene.create_layer();
                scene.set_layer(layer, None, 0.5);
                for member in 0..LAYER_MEMBERS {
                    scene.insert(tile(member).z(1).layer(layer));
                }
                self.layers.push(layer);
                for _ in 0..self.size / ROW_NODES {
                    self.append_row(scene);
                }
            }
            Case::Churn => {
                for index in 0..self.size {
                    let label = self.random.next();
                    self.live.push(scene.insert(tile(index).order(label)));
                }
            }
            Case::SharedTexture => {
                for index in 0..self.size {
                    self.live.push(scene.insert(self.image(index, 0)));
                }
            }
            Case::ImagesBlink => {
                for index in 0..self.size {
                    let node = match index % 2 {
                        0 => self.image(index, index % IMAGE_TEXTURES),
                        _ => tile(index),
                    };
                    self.live.push(scene.insert(node));
                }
                self.blink = Some(self.live[1]);
            }
        }
    }

    fn image(&self, index: usize, texture: usize) -> Node {
        Node::image(cell(index), self.textures[texture])
    }

    fn append_row(&mut self, scene: &mut Scene) {
        let row = self.next_row;
        self.next_row += 1;
        for part in 0..ROW_NODES {
            let index = row * ROW_NODES + part;
            let label = index as u64;
            self.live.push(scene.insert(tile(index).order(label)));
        }
    }

    fn step(&mut self, frame: usize, scene: &mut Scene) {
        match self.case {
            Case::Fades => {
                for (at, layer) in self.layers.iter().enumerate() {
                    let phase = frame as f32 * 0.1 + at as f32;
                    scene.set_layer(*layer, None, 0.5 + 0.3 * phase.sin());
                }
            }
            Case::FadeStagger => {
                let at = frame % self.layers.len();
                let opacity = match (frame / self.layers.len()) % 2 {
                    0 => 1.0,
                    _ => 0.5,
                };
                scene.set_layer(self.layers[at], None, opacity);
            }
            Case::FadeRelayer => {
                for (at, (_, layer)) in self.groups.iter().enumerate() {
                    if let Some(layer) = layer {
                        let phase = frame as f32 * 0.1 + at as f32;
                        scene.set_layer(*layer, None, 0.5 + 0.3 * phase.sin());
                    }
                }
                let (members, fading) = &mut self.groups[frame % FADING_LAYERS];
                let layer = match fading.take() {
                    Some(layer) => {
                        scene.remove_layer(layer);
                        None
                    }
                    None => {
                        let layer = scene.create_layer();
                        scene.set_layer(layer, None, 0.5);
                        *fading = Some(layer);
                        Some(layer)
                    }
                };
                for member in members.iter() {
                    scene.edit(*member).layer(layer);
                }
            }
            Case::Scrolling => {
                let gone: Vec<NodeId> = self.live.drain(..ROWS_PER_FRAME * ROW_NODES).collect();
                for id in gone {
                    scene.remove(id);
                }
                for _ in 0..ROWS_PER_FRAME {
                    self.append_row(scene);
                }
            }
            Case::Churn => {
                for _ in 0..CHURN_PER_FRAME {
                    let at = self.random.below(self.live.len());
                    let label = self.random.next();
                    scene.edit(self.live[at]).order(label);
                    let at = self.random.below(self.live.len());
                    scene.remove(self.live.swap_remove(at));
                    let label = self.random.next();
                    let index = self.random.below(self.size);
                    self.live.push(scene.insert(tile(index).order(label)));
                }
            }
            Case::SharedTexture => {
                let count = self.size / SHARED_REMOVED_SHARE;
                for _ in 0..count {
                    let at = self.random.below(self.live.len());
                    scene.remove(self.live.swap_remove(at));
                }
                for index in 0..count {
                    self.live.push(scene.insert(self.image(index, 0)));
                }
            }
            Case::ImagesBlink => {
                let shade = (frame % 2) as f32;
                let id = self.blink.expect("blinking node");
                scene.edit(id).fill(Color::rgb(shade, shade, shade));
            }
        }
    }
}

struct Timings {
    ui: Vec<Duration>,
    paint: Vec<Duration>,
}

fn median(samples: &mut [Duration]) -> f64 {
    samples.sort_unstable();
    samples[samples.len() / 2].as_secs_f64() * 1e6
}

fn percentile_90(samples: &mut [Duration]) -> f64 {
    samples.sort_unstable();
    samples[samples.len() * 9 / 10].as_secs_f64() * 1e6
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

fn run(renderer: &mut Renderer, case: Case, size: usize, frames: usize) -> Timings {
    let textures = textures(renderer);
    let mut workload = Workload::new(case, size, textures.clone());
    let mut ui = Scene::new();
    let mut mirror = Scene::new();
    let mut frame = SceneFrame::default();
    let mut preparer: Preparer = renderer.preparer();
    let mut target = renderer.create_target(64, 64).expect("offscreen target");
    workload.build(&mut ui);
    ui.take_frame(&mut frame);
    mirror.apply(&mut frame);
    renderer
        .draw(&mut mirror, &mut target)
        .expect("first frame draws");
    let mut timings = Timings {
        ui: Vec::with_capacity(frames),
        paint: Vec::with_capacity(frames),
    };
    for at in 0..WARM_FRAMES + frames {
        let started = Instant::now();
        workload.step(at, &mut ui);
        ui.take_frame(&mut frame);
        let handed = Instant::now();
        mirror.apply(&mut frame);
        preparer.prepare(&mut mirror).expect("prepare");
        let prepared = Instant::now();
        if at >= WARM_FRAMES {
            timings.ui.push(handed - started);
            timings.paint.push(prepared - handed);
        }
    }
    drop(mirror);
    drop(ui);
    for texture in textures {
        renderer.textures().destroy(texture);
    }
    timings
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
            .app_name("render-scene-bench")
            .build()
            .expect("Vulkan 1.3 device"),
    )
    .expect("Vulkan 1.3 device");
    println!("| case | nodes | ui p50 µs | ui p90 µs | paint p50 µs | paint p90 µs |");
    println!("|---|---:|---:|---:|---:|---:|");
    for case in Case::ALL {
        if !filters.is_empty() && !filters.iter().any(|name| case.name().contains(name)) {
            continue;
        }
        for size in SIZES {
            let mut timings = run(&mut renderer, case, size, frames);
            println!(
                "| {} | {size} | {:.1} | {:.1} | {:.1} | {:.1} |",
                case.name(),
                median(&mut timings.ui),
                percentile_90(&mut timings.ui),
                median(&mut timings.paint),
                percentile_90(&mut timings.paint),
            );
        }
    }
}
