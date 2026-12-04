use rikka_gpu::Pixels;
use rikka_renderer::{LayerId, Node, NodeId, OffscreenTarget, Scene, SceneFrame, TextureId};
use rikka_test_renderer::TestRenderer;
use rikka_types::{Color, Rect};

const SIDE: u32 = 128;

const STEPS: usize = 60;

const LAYERED_SEEDS: u64 = 64;

const FLAT_SEEDS: u64 = 24;

const OPENING_NODES: usize = 30;

const WIDE_OPENING_NODES: usize = 150;

const BANDED_SEEDS: u64 = 48;

const CHURNED_SEEDS: u64 = 32;

const CHURNED_SWAPS: usize = 20;

const CHURNED_RERANKS: usize = 50;

const CHURNED_EDITS: usize = 4;

const BAND: u64 = 100;

const BAND_WIDTH: usize = 5;

const ROOT_LABELS: usize = 1000;

const OPACITIES: [f32; 4] = [0.0, 0.25, 0.6, 1.0];

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer("rikka-renderer-incremental")
        .expect("a Vulkan 1.3 device is required for these tests")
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

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn unit(&mut self) -> f32 {
        self.below(1000) as f32 / 1000.0
    }
}

#[derive(Clone, Copy)]
struct Shape {
    id: Option<NodeId>,
    rect: Rect,
    fill: Color,
    z: i32,
    stack: u64,
    label: u64,
    layer: Option<usize>,
    visible: bool,
    image: Option<usize>,
}

impl Shape {
    fn id(&self) -> NodeId {
        self.id.expect("shape is in the scene")
    }

    fn node(&self, textures: &[TextureId], layer: Option<LayerId>) -> Node {
        let node = match self.image {
            Some(texture) => Node::image(self.rect, textures[texture]),
            None => Node::rect(self.rect),
        }
        .fill(self.fill)
        .z(self.z)
        .stack(self.stack)
        .order(self.label)
        .visible(self.visible);
        match layer {
            Some(layer) => node.layer(layer),
            None => node,
        }
    }
}

struct Fade {
    id: LayerId,
    parent: Option<usize>,
    opacity: f32,
    live: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Spread {
    Flat,
    Layered,
    Banded,
    Churned,
}

struct Model {
    random: Random,
    spread: Spread,
    shapes: Vec<Shape>,
    fades: Vec<Fade>,
    textures: Vec<TextureId>,
}

impl Model {
    fn layered(&self) -> bool {
        matches!(self.spread, Spread::Layered | Spread::Banded)
    }

    fn plane(&mut self) -> (i32, u64) {
        match self.spread {
            Spread::Banded => (0, 0),
            _ => (self.random.below(2) as i32, self.random.below(2) as u64),
        }
    }

    fn label(&mut self, layer: Option<usize>) -> u64 {
        match (self.spread, layer) {
            (Spread::Banded, Some(fade)) => {
                BAND * (fade as u64 + 1) + self.random.below(BAND_WIDTH) as u64
            }
            (Spread::Banded | Spread::Churned, None) => self.random.below(ROOT_LABELS) as u64,
            _ => self.random.below(8) as u64,
        }
    }

    fn live_fade(&mut self) -> Option<usize> {
        let live: Vec<usize> = (0..self.fades.len())
            .filter(|at| self.fades[*at].live)
            .collect();
        (!live.is_empty()).then(|| live[self.random.below(live.len())])
    }

    fn chain_is_live(&self, mut at: Option<usize>) -> bool {
        while let Some(index) = at {
            if !self.fades[index].live {
                return false;
            }
            at = self.fades[index].parent;
        }
        true
    }

    fn pick_parent(&mut self, child: usize) -> Option<usize> {
        let candidates: Vec<usize> = (0..child).filter(|at| self.fades[*at].live).collect();
        if candidates.is_empty() || self.random.chance(50) {
            return None;
        }
        Some(candidates[self.random.below(candidates.len())])
    }

    fn random_shape(&mut self, scene: &mut Scene) -> Shape {
        let rect = Rect::new(
            self.random.below(100) as f32,
            self.random.below(100) as f32,
            8.0 + self.random.below(32) as f32,
            8.0 + self.random.below(32) as f32,
        );
        let alpha = match self.random.chance(50) {
            true => 0.6,
            false => 1.0,
        };
        let fill = Color::rgba(
            self.random.unit(),
            self.random.unit(),
            self.random.unit(),
            alpha,
        );
        let layer = match self.layered() && self.random.chance(60) {
            true => self.live_fade(),
            false => None,
        };
        let (z, stack) = self.plane();
        let label = self.label(layer);
        let mut shape = Shape {
            id: None,
            rect,
            fill,
            z,
            stack,
            label,
            layer,
            visible: true,
            image: self.random.chance(15).then(|| self.random.below(2)),
        };
        let layer = layer.map(|at| self.fades[at].id);
        shape.id = Some(scene.insert(shape.node(&self.textures, layer)));
        shape
    }

    fn create_fade(&mut self, scene: &mut Scene) {
        let id = scene.create_layer();
        self.fades.push(Fade {
            id,
            parent: None,
            opacity: 1.0,
            live: true,
        });
        let at = self.fades.len() - 1;
        let parent = self.pick_parent(at);
        let opacity = OPACITIES[self.random.below(OPACITIES.len())];
        self.set_fade(scene, at, parent, opacity);
    }

    fn set_fade(&mut self, scene: &mut Scene, at: usize, parent: Option<usize>, opacity: f32) {
        let parent = parent.filter(|parent| self.chain_is_live(Some(*parent)));
        let parent_id = parent.map(|parent| self.fades[parent].id);
        scene.set_layer(self.fades[at].id, parent_id, opacity);
        self.fades[at].parent = parent;
        self.fades[at].opacity = opacity;
    }

    fn swap_neighbours(&mut self, scene: &mut Scene) {
        let mut painted: Vec<usize> = (0..self.shapes.len()).collect();
        painted.sort_by_key(|at| {
            let shape = &self.shapes[*at];
            (shape.z, shape.stack, shape.label, *at)
        });
        let at = self.random.below(painted.len() - 1);
        let (lower, upper) = (painted[at], painted[at + 1]);
        let (first, second) = (self.shapes[lower], self.shapes[upper]);
        if (first.z, first.stack) != (second.z, second.stack) {
            return;
        }
        self.shapes[lower].label = second.label;
        self.shapes[upper].label = first.label;
        scene.edit(first.id()).order(second.label);
        scene.edit(second.id()).order(first.label);
    }

    fn edit(&mut self, scene: &mut Scene) {
        if self.spread == Spread::Churned && self.shapes.len() > 1 {
            match self.random.below(100) {
                roll if roll < CHURNED_SWAPS => return self.swap_neighbours(scene),
                roll if roll < CHURNED_SWAPS + CHURNED_RERANKS => {
                    let at = self.random.below(self.shapes.len());
                    let label = self.label(None);
                    self.shapes[at].label = label;
                    scene.edit(self.shapes[at].id()).order(label);
                    return;
                }
                _ => {}
            }
        }
        let choice = self.random.below(100);
        let shape = (!self.shapes.is_empty()).then(|| self.random.below(self.shapes.len()));
        match (choice, shape) {
            (0..30, _) | (_, None) => {
                let shape = self.random_shape(scene);
                self.shapes.push(shape);
            }
            (30..45, Some(at)) => {
                let shape = self.shapes.remove(at);
                assert!(scene.remove(shape.id()));
            }
            (45..55, Some(at)) if self.spread == Spread::Banded => {
                let label = self.label(self.shapes[at].layer);
                self.shapes[at].label = label;
                scene.edit(self.shapes[at].id()).order(label);
            }
            (45..55, Some(at)) => {
                let shape = &mut self.shapes[at];
                let mut edit = scene.edit(shape.id());
                match self.random.below(3) {
                    0 => {
                        shape.z = self.random.below(2) as i32;
                        edit.z(shape.z);
                    }
                    1 => {
                        shape.stack = self.random.below(2) as u64;
                        edit.stack(shape.stack);
                    }
                    _ => {
                        shape.label = self.random.below(8) as u64;
                        edit.order(shape.label);
                    }
                }
            }
            (55..65, Some(at)) if self.layered() => {
                let layer = match self.random.chance(30) {
                    true => None,
                    false => self.live_fade(),
                };
                let label = match self.spread {
                    Spread::Banded => self.label(layer),
                    _ => self.shapes[at].label,
                };
                self.shapes[at].layer = layer;
                self.shapes[at].label = label;
                let id = layer.map(|layer| self.fades[layer].id);
                scene.edit(self.shapes[at].id()).layer(id).order(label);
            }
            (55..75, Some(at)) => {
                let shape = &mut self.shapes[at];
                let (dx, dy) = (
                    self.random.below(9) as f32 - 4.0,
                    self.random.below(9) as f32,
                );
                shape.rect = match self.random.chance(60) {
                    true => shape.rect.translate(rikka_types::Point::new(dx, dy - 4.0)),
                    false => Rect::new(
                        shape.rect.min_x(),
                        shape.rect.min_y(),
                        shape.rect.width() + dx,
                        shape.rect.height() + dy,
                    ),
                };
                scene.edit(shape.id()).rect(shape.rect);
            }
            (75..80, Some(at)) => {
                let shape = &mut self.shapes[at];
                shape.fill = Color::rgba(self.random.unit(), 0.5, self.random.unit(), 1.0);
                scene.edit(shape.id()).fill(shape.fill);
            }
            (80..85, Some(at)) => {
                let shape = &mut self.shapes[at];
                shape.visible = !shape.visible;
                scene.edit(shape.id()).visible(shape.visible);
            }
            (85..100, Some(_)) if self.layered() => match self.random.below(10) {
                0..5 => {
                    if let Some(at) = self.live_fade() {
                        let opacity = OPACITIES[self.random.below(OPACITIES.len())];
                        let parent = self.fades[at].parent;
                        self.set_fade(scene, at, parent, opacity);
                    }
                }
                5..7 => {
                    if let Some(at) = self.live_fade() {
                        let parent = self.pick_parent(at);
                        let opacity = self.fades[at].opacity;
                        self.set_fade(scene, at, parent, opacity);
                    }
                }
                7..9 => self.create_fade(scene),
                _ => {
                    if let Some(at) = self.live_fade() {
                        self.fades[at].live = false;
                        scene.remove_layer(self.fades[at].id);
                    }
                }
            },
            (_, Some(at)) => {
                let label = self.label(self.shapes[at].layer);
                self.shapes[at].label = label;
                scene.edit(self.shapes[at].id()).order(label);
            }
        }
    }

    fn fresh(&self) -> Scene {
        let mut scene = Scene::new();
        scene.set_background(Color::rgb(0.1, 0.1, 0.2));
        let ids: Vec<Option<LayerId>> = self
            .fades
            .iter()
            .map(|fade| fade.live.then(|| scene.create_layer()))
            .collect();
        for (fade, id) in self.fades.iter().zip(&ids) {
            if let Some(id) = id {
                let parent = fade.parent.and_then(|parent| ids[parent]);
                scene.set_layer(*id, parent, fade.opacity);
            }
        }
        for shape in &self.shapes {
            let layer = shape.layer.and_then(|layer| ids[layer]);
            scene.insert(shape.node(&self.textures, layer));
        }
        scene
    }
}

fn textures(renderer: &mut TestRenderer) -> Vec<TextureId> {
    let textures = renderer.textures();
    [[255u8, 64, 32, 255], [32, 200, 255, 160]]
        .into_iter()
        .map(|texel| {
            let data: Vec<u8> = texel.iter().copied().cycle().take(4 * 4 * 4).collect();
            textures
                .create(Pixels::premultiplied(4, 4, data))
                .expect("texture upload")
        })
        .collect()
}

fn pixels(renderer: &mut TestRenderer, scene: &mut Scene, target: &mut OffscreenTarget) -> Vec<u8> {
    renderer.draw(scene, &mut *target).expect("frame draws");
    renderer.read_pixels(target).expect("pixels read back")
}

fn replay(renderer: &mut TestRenderer, seed: u64, spread: Spread) {
    let mut model = Model {
        random: Random(seed),
        spread,
        shapes: Vec::new(),
        fades: Vec::new(),
        textures: textures(renderer),
    };
    let mut source = Scene::new();
    let mut mirror = Scene::new();
    let mut frame = SceneFrame::default();
    let mut kept = renderer.create_target(SIDE, SIDE).unwrap();
    let mut whole = renderer.create_target(SIDE, SIDE).unwrap();
    source.set_background(Color::rgb(0.1, 0.1, 0.2));
    if model.layered() {
        for _ in 0..3 {
            model.create_fade(&mut source);
        }
    }
    let opening = match spread {
        Spread::Banded | Spread::Churned => WIDE_OPENING_NODES,
        _ => OPENING_NODES,
    };
    for _ in 0..opening {
        let shape = model.random_shape(&mut source);
        model.shapes.push(shape);
    }
    for step in 0..STEPS {
        if step > 0 {
            let edits = match spread {
                Spread::Churned => CHURNED_EDITS + model.random.below(CHURNED_EDITS),
                _ => 1 + model.random.below(3),
            };
            for _ in 0..edits {
                model.edit(&mut source);
            }
        }
        source.take_frame(&mut frame);
        mirror.apply(&mut frame);
        let repaired = pixels(renderer, &mut mirror, &mut kept);
        let expected = pixels(renderer, &mut model.fresh(), &mut whole);
        if repaired != expected {
            mirror.damage_all();
            let whole_again = pixels(renderer, &mut mirror, &mut kept);
            let fault = match whole_again == expected {
                true => "its damage missed a change",
                false => "its kept order or layers differ",
            };
            panic!(
                "seed {seed:#x} step {step}: the incrementally kept frame differs from a fresh draw: {fault}"
            );
        }
    }
    for texture in model.textures {
        renderer.textures().destroy(texture);
    }
}

#[test]
fn layered_edits_through_a_mirror_match_a_fresh_draw() {
    let mut renderer = renderer();
    for seed in 0x5EED_0001..0x5EED_0001 + LAYERED_SEEDS {
        replay(&mut renderer, seed, Spread::Layered);
    }
}

#[test]
fn banded_layer_edits_through_a_mirror_match_a_fresh_draw() {
    let mut renderer = renderer();
    for seed in 0x5EED_2001..0x5EED_2001 + BANDED_SEEDS {
        replay(&mut renderer, seed, Spread::Banded);
    }
}

#[test]
fn churned_flat_reranks_through_a_mirror_match_a_fresh_draw() {
    let mut renderer = renderer();
    for seed in 0x5EED_3001..0x5EED_3001 + CHURNED_SEEDS {
        replay(&mut renderer, seed, Spread::Churned);
    }
}

#[test]
fn flat_edits_through_a_mirror_match_a_fresh_draw() {
    let mut renderer = renderer();
    for seed in 0x5EED_1001..0x5EED_1001 + FLAT_SEEDS {
        replay(&mut renderer, seed, Spread::Flat);
    }
}
