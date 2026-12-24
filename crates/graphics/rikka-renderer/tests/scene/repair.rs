use std::cell::RefCell;

use rikka_gpu::Pixels;
use rikka_renderer::{
    Blur, GroupClip, GroupId, LayerId, Node, NodeId, OffscreenTarget, RenderOutput, Scene,
    SceneFrame, Stroke, TextureId,
};
use rikka_test_property::{Property, Source};
use rikka_test_renderer::TestRenderer;
use rikka_text::TextSpec;
use rikka_types::{Color, CornerRadii, Gradient, Lens, Point, Rect, RoundedRect};

const SIDE: u32 = 160;

const GROUPS: usize = 4;

const LAYERS: usize = 2;

const ROUNDED: u8 = 1;

const REBLURRED: u8 = 3;

const WORDS: [&str; 4] = ["Rikka", "damage", "tracks\nevery\nrow", "tracks\nonly\nrow"];

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer("rikka-renderer-repair")
        .expect("a Vulkan 1.3 device is required for these tests")
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Rect,
    Rounded,
    Circle,
    Shadow,
    Image,
    Text(usize),
    Glass { lens: Option<Lens> },
}

impl Kind {
    fn is_glass(self) -> bool {
        matches!(self, Kind::Glass { .. })
    }
}

#[derive(Clone, Copy, Debug)]
struct Painted {
    kind: Kind,
    rect: Rect,
    radii: CornerRadii,
    fill: Color,
    gradient: Option<Gradient>,
    stroke: Option<Stroke>,
    clip: Option<RoundedRect>,
    clip_in: Option<usize>,
    cutout: Option<RoundedRect>,
    opacity: f32,
    group: Option<usize>,
    escapes: bool,
    layer: Option<usize>,
    visible: bool,
    label: u64,
}

#[derive(Clone, Copy, Debug)]
struct Placed {
    parent: Option<usize>,
    offset: Point,
    clip: GroupClip,
}

#[derive(Clone, Debug)]
enum Op {
    Insert(Painted),
    Remove(usize),
    Reshape { node: usize, like: Painted },
    Recolor { node: usize, like: Painted },
    Reclip { node: usize, like: Painted },
    Restack { node: usize, label: u64 },
    Relayer { node: usize, layer: Option<usize> },
    Fade { layer: usize, opacity: f32 },
    Show { node: usize, visible: bool },
    Rewrite { node: usize, words: usize },
    Move { node: usize, by: Point },
    Place { group: usize, like: Placed },
    Scroll { group: usize, by: Point },
}

#[derive(Debug)]
struct Session {
    groups: Vec<Placed>,
    layers: Vec<f32>,
    nodes: Vec<Painted>,
    steps: Vec<Step>,
}

#[derive(Clone, Debug)]
struct Step {
    ops: Vec<Op>,
    is_drawn: bool,
}

fn coordinate(source: &mut Source, low: i16, high: i16) -> f32 {
    f32::from(source.int(low..=high)) + source.weighted(&[(6, 0.0), (1, 0.5), (1, 0.25)])
}

fn area(source: &mut Source) -> Rect {
    if source.chance(0.15) {
        return Rect::new(
            coordinate(source, -20, 30),
            coordinate(source, -20, 30),
            coordinate(source, 100, 170),
            coordinate(source, 100, 170),
        );
    }
    Rect::new(
        coordinate(source, -10, 140),
        coordinate(source, -10, 140),
        coordinate(source, 4, 70),
        coordinate(source, 4, 70),
    )
}

fn radii(source: &mut Source) -> CornerRadii {
    let mut radius = || f32::from(source.pick(&[0u8, 0, 4, 9, 20]));
    CornerRadii::new(radius(), radius(), radius(), radius())
}

fn shape(source: &mut Source) -> RoundedRect {
    RoundedRect::new(area(source), radii(source))
}

fn color(source: &mut Source) -> Color {
    let mut channel = || f32::from(source.int(0..=10u8)) / 10.0;
    let (red, green, blue) = (channel(), channel(), channel());
    Color::rgba(red, green, blue, source.pick(&[1.0, 1.0, 0.6]))
}

fn some<T>(source: &mut Source, chance: f64, make: impl Fn(&mut Source) -> T) -> Option<T> {
    source.chance(chance).then(|| make(source))
}

fn painted(source: &mut Source) -> Painted {
    Painted {
        kind: source.pick(&[
            Kind::Rect,
            Kind::Rounded,
            Kind::Rounded,
            Kind::Circle,
            Kind::Shadow,
            Kind::Image,
            Kind::Text(0),
            Kind::Text(2),
        ]),
        rect: area(source),
        radii: radii(source),
        fill: color(source),
        gradient: some(source, 0.15, |source| {
            Gradient::linear(0.7, color(source), color(source))
        }),
        stroke: some(source, 0.4, |source| {
            Stroke::new(source.pick(&[1.0, 2.0, 5.0]), color(source))
        }),
        clip: some(source, 0.4, shape),
        clip_in: some(source, 0.5, |source| source.below(GROUPS)),
        cutout: some(source, 0.1, shape),
        opacity: source.pick(&[1.0, 1.0, 1.0, 0.5]),
        group: some(source, 0.7, |source| source.below(GROUPS)),
        escapes: source.chance(0.1),
        layer: layer(source),
        visible: source.chance(0.9),
        label: source.int(0..=9u64),
    }
}

fn layer(source: &mut Source) -> Option<usize> {
    some(source, 0.15, |source| source.below(LAYERS))
}

fn faded(source: &mut Source) -> f32 {
    source.pick(&[1.0, 0.7, 0.3, 0.0])
}

fn placed(source: &mut Source, at: usize) -> Placed {
    Placed {
        parent: match at {
            0 => None,
            _ => some(source, 0.6, |source| source.below(at)),
        },
        offset: offset(source),
        clip: match source.below(6) {
            0..=2 => GroupClip::Inherit,
            3 | 4 => GroupClip::Narrow(shape(source)),
            _ => GroupClip::Only(some(source, 0.5, shape)),
        },
    }
}

fn offset(source: &mut Source) -> Point {
    Point::new(
        f32::from(source.int(-12..=12i8)),
        f32::from(source.int(-12..=12i8)),
    )
}

fn op(source: &mut Source) -> Op {
    let node = source.below(40);
    match source.below(18) {
        0 | 1 => Op::Insert(painted(source)),
        2 => Op::Remove(node),
        3..=5 => Op::Reshape {
            node,
            like: painted(source),
        },
        6 => Op::Recolor {
            node,
            like: painted(source),
        },
        7 | 8 => Op::Reclip {
            node,
            like: painted(source),
        },
        9 => Op::Restack {
            node,
            label: source.int(0..=9u64),
        },
        10 => Op::Show {
            node,
            visible: source.bool(),
        },
        11 => Op::Rewrite {
            node,
            words: source.below(WORDS.len()),
        },
        12 | 13 => Op::Move {
            node,
            by: offset(source),
        },
        14 => Op::Relayer {
            node,
            layer: layer(source),
        },
        15 => Op::Fade {
            layer: source.below(LAYERS),
            opacity: faded(source),
        },
        16 => {
            let group = source.below(GROUPS);
            Op::Place {
                group,
                like: placed(source, group),
            }
        }
        _ => Op::Scroll {
            group: source.below(GROUPS),
            by: offset(source),
        },
    }
}

fn session(source: &mut Source) -> Session {
    Session {
        groups: (0..GROUPS).map(|at| placed(source, at)).collect(),
        layers: (0..LAYERS).map(|_| faded(source)).collect(),
        nodes: source.vec(1..=14, painted),
        steps: source.vec(1..=10, |source| Step {
            ops: source.vec(1..=3, op),
            is_drawn: source.chance(0.8),
        }),
    }
}

fn frosted(source: &mut Source) -> Session {
    let mut session = session(source);
    for _ in 0..=source.below(2) {
        let at = source.below(session.nodes.len() + 1);
        session.nodes.insert(
            at,
            Painted {
                kind: Kind::Glass {
                    lens: source.pick(&[None, None, Some(Lens::flat()), Some(Lens::new())]),
                },
                rect: Rect::new(
                    f32::from(source.int(0..=60u8)),
                    f32::from(source.int(0..=60u8)),
                    f32::from(source.int(40..=90u8)),
                    f32::from(source.int(40..=90u8)),
                ),
                fill: Color::rgba(1.0, 1.0, 1.0, 0.2),
                gradient: None,
                stroke: None,
                clip: None,
                cutout: None,
                opacity: 1.0,
                group: None,
                layer: None,
                visible: true,
                ..painted(source)
            },
        );
    }
    session
}

struct Built {
    scene: Scene,
    ids: Ids,
    nodes: Vec<NodeId>,
}

struct Ids {
    groups: Vec<GroupId>,
    layers: Vec<LayerId>,
}

fn fade(scene: &mut Scene, layers: &[LayerId], at: usize, opacity: f32) {
    let within = at.checked_sub(1).map(|outer| layers[outer]);
    scene.set_layer(layers[at], within, opacity);
}

fn place(scene: &mut Scene, groups: &[GroupId], at: usize, placed: &Placed) {
    scene.set_group(
        groups[at],
        placed.parent.map(|parent| groups[parent]),
        placed.offset,
    );
    scene.set_group_clip(groups[at], placed.clip);
}

fn node(painted: &Painted, ids: &Ids, texture: TextureId) -> Node {
    let groups = &ids.groups;
    let rect = painted.rect;
    let mut node = match painted.kind {
        Kind::Rect => Node::rect(rect),
        Kind::Rounded => Node::rounded_rect(rect, painted.radii),
        Kind::Glass { lens } => {
            let pane = Node::rounded_rect(rect, painted.radii).backdrop(Blur::with_radius(6.0));
            match lens {
                Some(lens) => pane.lens(lens),
                None => pane,
            }
        }
        Kind::Circle => Node::circle(rect.center(), rect.size.min_side() * 0.5),
        Kind::Shadow => Node::shadow(RoundedRect::new(rect, painted.radii), 4.0),
        Kind::Image => Node::image(rect, texture).radii(painted.radii),
        Kind::Text(words) => Node::text(rect, written(words)),
    }
    .fill(painted.fill)
    .opacity(painted.opacity)
    .visible(painted.visible)
    .order(painted.label);
    if let Some(gradient) = painted.gradient {
        node = node.fill_gradient(gradient);
    }
    if let Some(stroke) = painted.stroke {
        node = node.stroke(stroke);
    }
    if let Some(clip) = painted.clip {
        node = node.clip(clip);
    }
    if let Some(group) = painted.clip_in {
        node = node.clip_in(groups[group]);
    }
    if let Some(cutout) = painted.cutout {
        node = node.cut_out(cutout);
    }
    if let Some(layer) = painted.layer {
        node = node.layer(ids.layers[layer]);
    }
    match painted.group {
        Some(group) => node.group(groups[group]).clipped_by_group(!painted.escapes),
        None => node,
    }
}

fn written(words: usize) -> std::sync::Arc<rikka_text::TextLayout> {
    TextSpec::new(WORDS[words], 13.0).layout(None)
}

fn build(session: &Session, texture: TextureId) -> Built {
    let mut scene = Scene::new();
    scene.set_background(Color::rgb(0.1, 0.1, 0.2));
    let groups: Vec<GroupId> = session
        .groups
        .iter()
        .map(|_| scene.create_group())
        .collect();
    for (at, placed) in session.groups.iter().enumerate() {
        place(&mut scene, &groups, at, placed);
    }
    let layers: Vec<LayerId> = session
        .layers
        .iter()
        .map(|_| scene.create_layer())
        .collect();
    for (at, opacity) in session.layers.iter().enumerate() {
        fade(&mut scene, &layers, at, *opacity);
    }
    let ids = Ids { groups, layers };
    let nodes = session
        .nodes
        .iter()
        .map(|painted| scene.insert(node(painted, &ids, texture)))
        .collect();
    Built { scene, ids, nodes }
}

fn settle(built: &mut Built, at: usize, painted: &Painted) {
    let id = built.nodes[at];
    let mut edit = built.scene.edit(id);
    match painted.kind {
        Kind::Circle => {
            let rect = painted.rect;
            edit.rect(Rect::from_circle(rect.center(), rect.size.min_side() * 0.5));
        }
        Kind::Shadow => {
            edit.shadow(RoundedRect::new(painted.rect, painted.radii), 4.0);
        }
        Kind::Text(words) => {
            edit.rect(painted.rect).text(written(words));
        }
        Kind::Rect | Kind::Rounded | Kind::Glass { .. } | Kind::Image => {
            edit.rect(painted.rect).radii(painted.radii);
        }
    }
    edit.fill(painted.fill)
        .fill_gradient(painted.gradient)
        .stroke(painted.stroke)
        .cut_out(painted.cutout)
        .clip(painted.clip)
        .clip_in(painted.clip_in.map(|group| built.ids.groups[group]))
        .layer(painted.layer.map(|layer| built.ids.layers[layer]))
        .opacity(painted.opacity)
        .visible(painted.visible)
        .order(painted.label);
}

fn take(session: &mut Session, built: &mut Built, texture: TextureId, op: &Op) {
    let count = session.nodes.len();
    let still =
        |session: &Session, node: usize| node < count && !session.nodes[node].kind.is_glass();
    match *op {
        Op::Insert(ref painted) => {
            built
                .nodes
                .push(built.scene.insert(node(painted, &built.ids, texture)));
            session.nodes.push(*painted);
        }
        Op::Remove(node) if still(session, node) => {
            session.nodes.remove(node);
            assert!(built.scene.remove(built.nodes.remove(node)));
        }
        Op::Place { group, like } => {
            session.groups[group] = like;
            place(&mut built.scene, &built.ids.groups, group, &like);
        }
        Op::Fade { layer, opacity } => {
            session.layers[layer] = opacity;
            fade(&mut built.scene, &built.ids.layers, layer, opacity);
        }
        Op::Scroll { group, by } => {
            session.groups[group].offset += by;
            let placed = session.groups[group];
            place(&mut built.scene, &built.ids.groups, group, &placed);
        }
        Op::Reshape { node, ref like } if still(session, node) => {
            let painted = &mut session.nodes[node];
            painted.rect = like.rect;
            painted.radii = like.radii;
            painted.stroke = like.stroke;
            settle(built, node, &session.nodes[node]);
        }
        Op::Recolor { node, ref like } if still(session, node) => {
            let painted = &mut session.nodes[node];
            painted.fill = like.fill;
            painted.gradient = like.gradient;
            painted.opacity = like.opacity;
            settle(built, node, &session.nodes[node]);
        }
        Op::Reclip { node, ref like } if still(session, node) => {
            let painted = &mut session.nodes[node];
            painted.clip = like.clip;
            painted.clip_in = like.clip_in;
            painted.cutout = like.cutout;
            settle(built, node, &session.nodes[node]);
        }
        Op::Restack { node, label } if still(session, node) => {
            session.nodes[node].label = label;
            settle(built, node, &session.nodes[node]);
        }
        Op::Relayer { node, layer } if still(session, node) => {
            session.nodes[node].layer = layer;
            settle(built, node, &session.nodes[node]);
        }
        Op::Show { node, visible } if still(session, node) => {
            session.nodes[node].visible = visible;
            settle(built, node, &session.nodes[node]);
        }
        Op::Rewrite { node, words } if still(session, node) => {
            if let Kind::Text(written) = &mut session.nodes[node].kind {
                *written = words;
                settle(built, node, &session.nodes[node]);
            }
        }
        Op::Move { node, by } if still(session, node) => {
            let painted = &mut session.nodes[node];
            painted.rect = painted.rect.translate(by);
            settle(built, node, &session.nodes[node]);
        }
        _ => {}
    }
}

fn drawn(
    renderer: &mut TestRenderer,
    scene: &mut Scene,
    target: &mut OffscreenTarget,
) -> (RenderOutput, Vec<u8>) {
    let output = renderer.draw(scene, &mut *target).expect("frame draws");
    let pixels = renderer.read_pixels(target).expect("pixels read back");
    (output, pixels)
}

fn differing(got: &[u8], want: &[u8], tolerance: u8) -> Option<(usize, usize)> {
    got.iter()
        .zip(want)
        .position(|(got, want)| got.abs_diff(*want) > tolerance)
        .map(|at| {
            let pixel = at / 4;
            (pixel % SIDE as usize, pixel / SIDE as usize)
        })
}

const REPLAYS_WITHOUT_BLURS: usize = usize::MAX;

const REPLAYS_BEFORE_BLURS_PILE_UP: usize = 40;

struct Bench {
    renderer: Option<(TestRenderer, TextureId)>,
    replays: usize,
    most_replays: usize,
}

impl Bench {
    fn lasting(most_replays: usize) -> RefCell<Bench> {
        RefCell::new(Bench {
            renderer: None,
            replays: 0,
            most_replays,
        })
    }

    fn renderer(&mut self) -> (&mut TestRenderer, TextureId) {
        if self.replays.is_multiple_of(self.most_replays) {
            self.renderer = None;
        }
        self.replays += 1;
        let (renderer, texture) = self.renderer.get_or_insert_with(|| {
            let mut renderer = renderer();
            let texels: Vec<u8> = (0..16u8)
                .flat_map(|at| [at * 16, 255 - at * 16, 90, 255])
                .collect();
            let texture = renderer
                .textures()
                .create(Pixels::premultiplied(4, 4, texels))
                .expect("texture upload");
            (renderer, texture)
        });
        (renderer, *texture)
    }
}

fn replay(bench: &RefCell<Bench>, mut session: Session, tolerance: u8) {
    let mut bench = bench.borrow_mut();
    let (renderer, texture) = bench.renderer();
    let mut kept = [(); 2].map(|()| renderer.create_target(SIDE, SIDE).unwrap());
    let mut whole = renderer.create_target(SIDE, SIDE).unwrap();
    let mut built = build(&session, texture);
    let mut mirror = Scene::new();
    let mut frame = SceneFrame::default();
    let steps = std::mem::take(&mut session.steps);
    for at in 0..=steps.len() {
        let step = at.checked_sub(1).map(|at| &steps[at]);
        for op in step.into_iter().flat_map(|step| &step.ops) {
            take(&mut session, &mut built, texture, op);
        }
        built.scene.take_frame(&mut frame);
        mirror.apply(&mut frame);
        if step.is_some_and(|step| !step.is_drawn) {
            continue;
        }
        let (_, want) = drawn(renderer, &mut build(&session, texture).scene, &mut whole);
        let (_, got) = drawn(renderer, &mut mirror, &mut kept[at % 2]);
        if let Some((x, y)) = differing(&got, &want, tolerance) {
            mirror.damage_all();
            let (_, again) = drawn(renderer, &mut mirror, &mut kept[at % 2]);
            let fault = match differing(&again, &want, tolerance) {
                None => "its damage missed a change",
                Some(_) => "it draws something else even when drawn whole",
            };
            let pixel = (y * SIDE as usize + x) * 4;
            panic!(
                "step {at}: pixel ({x}, {y}) is {:?} where a fresh draw gives {:?}: {fault}",
                &got[pixel..pixel + 4],
                &want[pixel..pixel + 4],
            );
        }
    }
}

#[test]
fn repaired_frames_match_fresh_ones() {
    let bench = Bench::lasting(REPLAYS_WITHOUT_BLURS);
    Property::new()
        .cases(256)
        .check(session, |session| replay(&bench, session, ROUNDED));
}

#[test]
fn repaired_frames_under_glass_match_fresh_ones() {
    let bench = Bench::lasting(REPLAYS_BEFORE_BLURS_PILE_UP);
    Property::new()
        .cases(96)
        .check(frosted, |session| replay(&bench, session, REBLURRED));
}

fn covered(output: &RenderOutput) -> f32 {
    output
        .damage
        .iter()
        .map(|rect| rect.width() * rect.height())
        .sum()
}

#[test]
fn popup_leaving_a_crowded_scrolled_group_leaves_no_trail() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(SIDE, SIDE).unwrap();
    let mut scene = Scene::new();
    let list = scene.create_group();
    let popup = scene.create_group();
    let shown = Rect::new(0.0, 0.0, 60.0, 60.0);
    scene.set_group_clip(list, GroupClip::Narrow(RoundedRect::rect(shown)));
    scene.set_group(popup, Some(list), Point::ZERO);
    scene.set_group_clip(popup, GroupClip::Only(None));
    for row in 0..100 {
        scene.insert(
            Node::rect(Rect::new(4.0, row as f32 * 6.0, 40.0, 4.0))
                .fill(Color::WHITE)
                .group(list),
        );
    }
    scene.insert(
        Node::rect(Rect::new(80.0, 80.0, 30.0, 30.0))
            .fill(Color::rgb(1.0, 0.0, 0.0))
            .group(popup),
    );
    drawn(&mut renderer, &mut scene, &mut target);

    scene.set_group(list, None, Point::new(0.0, -20.0));
    let (_, got) = drawn(&mut renderer, &mut scene, &mut target);
    scene.damage_all();
    let (_, want) = drawn(&mut renderer, &mut scene, &mut target);
    assert_eq!(differing(&got, &want, ROUNDED), None);
}

#[test]
fn a_shape_that_only_touches_its_clip_draws_nothing() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(SIDE, SIDE).unwrap();
    let mut scene = Scene::new();
    let (_, empty) = drawn(&mut renderer, &mut scene, &mut target);
    let clip = Rect::new(20.0, 6.0, 40.0, 26.25);
    scene.insert(
        Node::rect(Rect::new(10.0, clip.max_y(), 100.0, 60.0))
            .fill(Color::WHITE)
            .clip(RoundedRect::rect(clip)),
    );
    let (_, touching) = drawn(&mut renderer, &mut scene, &mut target);
    assert_eq!(differing(&touching, &empty, 0), None);
}

const PANEL: Rect = Rect::new(10.0, 10.0, 140.0, 140.0);

struct Stage {
    panel: NodeId,
    beneath: NodeId,
    above: NodeId,
    text: NodeId,
    group: GroupId,
}

fn stage(scene: &mut Scene, panel: Node) -> Stage {
    let group = scene.create_group();
    scene.set_group_clip(group, GroupClip::Narrow(RoundedRect::rect(PANEL)));
    let beneath =
        scene.insert(Node::rect(Rect::new(40.0, 40.0, 50.0, 50.0)).fill(Color::rgb(1.0, 0.0, 0.0)));
    let panel = scene.insert(panel);
    let above =
        scene.insert(Node::rect(Rect::new(60.0, 60.0, 12.0, 12.0)).fill(Color::rgb(0.0, 0.0, 1.0)));
    let text = scene.insert(
        Node::text(Rect::new(20.0, 14.0, 120.0, 130.0), lines("seven"))
            .fill(Color::BLACK)
            .group(group),
    );
    Stage {
        panel,
        beneath,
        above,
        text,
        group,
    }
}

fn lines(fourth: &str) -> std::sync::Arc<rikka_text::TextLayout> {
    let text = format!("one\ntwo\nthree\n{fourth}\nfive\nsix\nnine\nten");
    TextSpec::new(text, 12.0).layout(None)
}

type Edit = fn(&mut Scene, &Stage);

#[test]
fn changes_repaint_only_where_pixels_change() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(SIDE, SIDE).unwrap();
    let solid = Node::rounded_rect(PANEL, 8.0)
        .fill(Color::WHITE)
        .stroke(Stroke::new(1.0, Color::BLACK));
    let glass = Node::rounded_rect(PANEL, 8.0)
        .fill(Color::WHITE.with_alpha(0.3))
        .backdrop(Blur::with_radius(12.0));
    let whole = PANEL.size.area();
    let cases: [(&str, &Node, f32, Edit); 9] = [
        ("a stroke", &solid, whole * 0.4, |scene, stage| {
            scene
                .edit(stage.panel)
                .stroke(Stroke::new(1.0, Color::rgb(0.0, 0.0, 1.0)));
        }),
        ("a growing panel", &solid, whole * 0.45, |scene, stage| {
            let grown = Rect::new(10.0, 10.0, 140.0, 146.0);
            scene.edit(stage.panel).rect(grown);
        }),
        ("a moving panel", &solid, whole * 0.6, |scene, stage| {
            let moved = PANEL.translate(Point::new(3.0, 0.0));
            scene.edit(stage.panel).rect(moved);
        }),
        ("a narrowing clip", &solid, whole * 0.3, |scene, stage| {
            let cut = Rect::new(10.0, 10.0, 140.0, 120.0);
            scene.set_group_clip(stage.group, GroupClip::Narrow(RoundedRect::rect(cut)));
        }),
        ("one row of text", &solid, whole * 0.4, |scene, stage| {
            scene.edit(stage.text).text(lines("severe"));
        }),
        ("what a panel covers", &solid, 0.0, |scene, stage| {
            scene.edit(stage.beneath).fill(Color::rgb(0.0, 1.0, 0.0));
        }),
        ("what a panel covers going", &solid, 0.0, |scene, stage| {
            scene.remove(stage.beneath);
        }),
        ("what stands on glass", &glass, 400.0, |scene, stage| {
            scene.edit(stage.above).fill(Color::rgb(0.0, 1.0, 0.0));
        }),
        ("what glass blurs", &glass, whole, |scene, stage| {
            scene.edit(stage.beneath).fill(Color::rgb(0.0, 1.0, 0.0));
        }),
    ];
    for (case, panel, most, edit) in cases {
        let mut scene = Scene::new();
        scene.set_background(Color::rgb(0.2, 0.2, 0.3));
        let stage = stage(&mut scene, panel.clone());
        drawn(&mut renderer, &mut scene, &mut target);
        edit(&mut scene, &stage);
        let (output, got) = drawn(&mut renderer, &mut scene, &mut target);
        let area = covered(&output);
        assert!(
            area <= most,
            "{case} repainted {area} px of {most}: {:?}",
            output.damage
        );
        scene.damage_all();
        let (_, want) = drawn(&mut renderer, &mut scene, &mut target);
        assert_eq!(differing(&got, &want, REBLURRED), None, "{case}");
    }
}
