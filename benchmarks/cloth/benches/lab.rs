#[path = "lab/acts.rs"]
mod acts;
#[path = "lab/body.rs"]
mod body;
#[path = "lab/bones.rs"]
mod bones;
#[path = "lab/crossings.rs"]
mod crossings;
#[path = "lab/measure.rs"]
mod measure;
#[path = "lab/picture.rs"]
mod picture;
#[path = "lab/solids.rs"]
mod solids;
#[path = "lab/stage.rs"]
mod stage;

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use rikka_gpu::Gpu;
use rikka_physics_cloth::{Cloth, Inputs};
use rikka_physics_tailor::{
    Anchor, Budget, ClothAsset, ClothSettings, Curve, Piece, PieceKind, Quality, Style,
};

use acts::{Act, ActKind};
use body::{PosedBody, palettes};
use bones::BoneReference;
use crossings::Crossings;
use measure::{FrameRecord, Measure};
use picture::{Picture, Surface, View};
use solids::Solids;
use stage::{Scenario, Stage};

const RATE: f32 = 60.0;
const GRAVITY: f32 = 7.84;
const REPORT_SPAN: f32 = 0.5;
const CULPRITS: usize = 12;
const HOLD: f32 = 4.5;
const HOMING: f32 = 1.5;
const ASTRAY: f32 = 0.03;

struct Options {
    model: PathBuf,
    motion: Option<PathBuf>,
    scenario: Scenario,
    act: Option<ActKind>,
    from: f32,
    seconds: Option<f32>,
    settle: f32,
    quality: Quality,
    out: Option<PathBuf>,
    every: u32,
    zoom: f32,
    solids: bool,
    home: bool,
    bones: bool,
    style: Vec<(String, f32)>,
    watch: Vec<(usize, usize)>,
    watch_span: (f32, f32),
    look: Option<usize>,
    out_from: f32,
}

impl Options {
    fn parse() -> Options {
        let mut options = Options {
            model: PathBuf::new(),
            motion: None,
            scenario: Scenario::Still,
            act: None,
            from: 0.0,
            seconds: None,
            settle: 3.0,
            quality: Quality::High,
            out: None,
            every: 30,
            zoom: 1.0,
            solids: false,
            home: false,
            bones: false,
            style: Vec::new(),
            watch: Vec::new(),
            watch_span: (0.0, f32::MAX),
            look: None,
            out_from: 0.0,
        };
        let mut arguments = std::env::args().skip(1);
        while let Some(flag) = arguments.next() {
            if flag == "--solids" {
                options.solids = true;
                continue;
            }
            if flag == "--home" {
                options.home = true;
                continue;
            }
            if flag == "--bones" {
                options.bones = true;
                continue;
            }
            let mut value = || arguments.next().unwrap_or_else(|| usage(&flag));
            match flag.as_str() {
                "--model" => options.model = value().into(),
                "--motion" => options.motion = Some(value().into()),
                "--scenario" => {
                    options.scenario = Scenario::parse(&value()).unwrap_or_else(|| usage(&flag));
                }
                "--act" => {
                    options.act = Some(ActKind::parse(&value()).unwrap_or_else(|| usage(&flag)));
                }
                "--from" => options.from = number(&value(), &flag),
                "--seconds" => options.seconds = Some(number(&value(), &flag)),
                "--settle" => options.settle = number(&value(), &flag),
                "--quality" => {
                    options.quality = match value().as_str() {
                        "low" => Quality::Low,
                        "medium" => Quality::Medium,
                        "high" => Quality::High,
                        _ => usage(&flag),
                    };
                }
                "--out" => options.out = Some(value().into()),
                "--every" => options.every = number(&value(), &flag).max(1.0) as u32,
                "--zoom" => options.zoom = number(&value(), &flag),
                "--style" => {
                    for pair in value().split(',') {
                        let (key, amount) = pair.split_once('=').unwrap_or_else(|| usage(&flag));
                        options.style.push((key.to_owned(), number(amount, &flag)));
                    }
                }
                "--watch" => {
                    for pair in value().split(',') {
                        let (piece, particle) =
                            pair.split_once(':').unwrap_or_else(|| usage(&flag));
                        options.watch.push((
                            number(piece, &flag) as usize,
                            number(particle, &flag) as usize,
                        ));
                    }
                }
                "--watch-from" => options.watch_span.0 = number(&value(), &flag),
                "--watch-to" => options.watch_span.1 = number(&value(), &flag),
                "--look" => options.look = Some(number(&value(), &flag) as usize),
                "--out-from" => options.out_from = number(&value(), &flag),
                _ => usage(&flag),
            }
        }
        if options.model.as_os_str().is_empty() {
            usage("--model");
        }
        options
    }
}

fn number(text: &str, flag: &str) -> f32 {
    text.parse().unwrap_or_else(|_| usage(flag))
}

fn usage(flag: &str) -> ! {
    eprintln!(
        "bad or missing {flag}\n\
         usage: lab --model <pmx> [--motion <vmd>] [--scenario still|motion|sit|turn] [--act lift|undress]\n\
         \x20          [--from <s>] [--seconds <s>] [--settle <s>] [--quality low|medium|high]\n\
         \x20          [--out <folder>] [--every <frames>] [--zoom <factor>] [--solids] [--home] [--bones]\n\
         \x20          [--style <field>=<value>,...] [--watch <piece>:<particle>,...]\n\
         \x20          [--watch-from <s>] [--watch-to <s>] [--look <piece>] [--out-from <s>]"
    );
    std::process::exit(2)
}

fn main() {
    let options = Options::parse();
    let mut stage = Stage::load(&options.model, options.motion.as_deref(), options.scenario);
    let lasts = stage.settles_after();
    println!("the scenario moves for {lasts:.2} s");
    if options.from > 0.0 && options.from >= lasts {
        eprintln!("--from {} starts after the last movement", options.from);
        std::process::exit(2);
    }
    let started = Instant::now();
    let mut asset = ClothAsset::build(
        &stage.model,
        &stage.anatomy,
        &ClothSettings::new(),
        Budget::from(options.quality),
    )
    .expect("the cloth asset builds");
    for piece in &mut asset.pieces {
        for (field, value) in &options.style {
            restyle(&mut piece.style, field, *value);
        }
    }
    let asset = Arc::new(asset);
    println!("tailored in {:.2} s", started.elapsed().as_secs_f64());
    describe(&asset);
    let compute = Gpu::builder()
        .app_name("rikka-cloth-lab")
        .compute_support()
        .build()
        .expect("a Vulkan 1.3 device that can compute")
        .compute()
        .expect("compute");
    let gravity = Vec3::new(0.0, -GRAVITY, 0.0);
    let mut cloth = Cloth::builder()
        .gravity(gravity)
        .floor(0.0)
        .quality(options.quality)
        .build(&compute)
        .expect("a cloth");
    cloth.set_profiling(true);
    let figure = cloth.add_figure(Arc::clone(&asset)).expect("a figure");

    let rest_body = PosedBody::new(&asset, &palettes(&asset, &stage.instance));
    let mut measure = Measure::new(&asset, &rest_body);
    let mut crossings = Crossings::new(&asset);
    crossings.describe_rest(&asset, &stage.model);
    let act = options
        .act
        .map(|kind| Act::new(kind, &asset, stage.anatomy.forward()));
    let moving = options.seconds.unwrap_or_else(|| {
        let acting = options.act.map_or(0.0, ActKind::span);
        (stage.settles_after() - options.from).max(acting)
    });
    let lead = if options.home { HOLD } else { 0.0 };
    let frames = ((lead + moving + options.settle) * RATE).ceil() as u32;
    let mut spans: BTreeMap<&'static str, f64> = BTreeMap::new();
    let mut walls = Vec::new();
    if let Some(out) = &options.out {
        std::fs::create_dir_all(out).expect("the output folder");
    }
    let mut home = Vec::new();
    let mut reference = options.bones.then(|| {
        BoneReference::new(
            Stage::load(&options.model, options.motion.as_deref(), options.scenario),
            Arc::clone(&asset),
            RATE,
            gravity,
        )
    });
    for frame in 0..frames {
        let elapsed = frame as f32 / RATE;
        let time = options.from + (elapsed - lead).clamp(0.0, moving);
        let clock = f64::from(options.from + elapsed);
        stage.pose(time);
        let homing = options.home.then(|| {
            let leaving = ((lead - elapsed) / HOMING).clamp(0.0, 1.0);
            let returning = ((elapsed - lead - moving) / HOMING).clamp(0.0, 1.0);
            leaving.max(returning)
        });
        if let Some(share) = homing {
            stage.go_home(share);
        }
        let before = Instant::now();
        let inputs = Inputs::new().figure(figure, &stage.instance);
        let inputs = match &act {
            Some(act) => act.onto(inputs, figure, elapsed),
            None => inputs,
        };
        cloth.advance(clock, &inputs).expect("a step");
        let positions = cloth
            .read_positions(&[figure])
            .expect("positions")
            .remove(0);
        if frame == ((lead - HOMING) * RATE) as u32 {
            home = positions.clone();
        }
        if frame + 1 == frames && options.home {
            astray(&asset, &home, &positions);
        }
        for span in cloth.profile().expect("a profile") {
            *spans.entry(span.name).or_default() += span.milliseconds;
        }
        walls.push(before.elapsed().as_secs_f64() * 1000.0);
        let body = PosedBody::new(&asset, &palettes(&asset, &stage.instance));
        let targets = body.targets(&asset);
        if let Some(reference) = &mut reference {
            reference.observe(time, clock, homing, &targets);
        }
        let sunk = measure.observe(elapsed, &positions, &body, &targets);
        let held = cloth.read_body(figure).expect("the collision body");
        crossings.observe(
            elapsed,
            asset.pieces.len(),
            &positions,
            &body.vertices,
            &held,
        );
        if elapsed >= options.watch_span.0 && elapsed <= options.watch_span.1 {
            for &(piece, particle) in &options.watch {
                let at = piece_range(&asset, piece).start + particle;
                let (now, target) = (positions[at], targets[at]);
                let anchored = match asset.pieces[piece].particles[particle].anchor {
                    Anchor::Skinned { .. } => "skinned",
                    Anchor::Surface { .. } => "surface",
                };
                println!(
                    "watch {elapsed:.3} {piece}:{particle} at {:+.4} {:+.4} {:+.4} target {:+.4} {:+.4} {:+.4} body {:+.4} solid {:+.4} {anchored} target body {:+.4} support {:+.3} depth {:.2}",
                    now.x,
                    now.y,
                    now.z,
                    target.x,
                    target.y,
                    target.z,
                    body.signed_distance(now).unwrap_or(f32::MAX),
                    body.solid_distance(now),
                    body.signed_distance(target).unwrap_or(f32::MAX),
                    asset.pieces[piece].particles[particle].support,
                    asset.pieces[piece].particles[particle].depth,
                );
            }
        }
        if let Some(out) = &options.out
            && (frame % options.every == 0 || frame + 1 == frames)
            && elapsed >= options.out_from
        {
            let solids = options
                .solids
                .then(|| Solids::posed(&asset, &stage.instance));
            let shown = match &solids {
                Some(solids) => (&solids.positions[..], &solids.triangles[..]),
                None => (&body.vertices[..], &body.triangles[..]),
            };
            let looked = options
                .look
                .map(|piece| &positions[piece_range(&asset, piece)]);
            let picture = draw(
                &stage,
                &asset,
                shown,
                &positions,
                &sunk,
                options.zoom,
                looked,
            );
            picture.save(&out.join(format!("frame-{frame:05}.png")));
        }
    }
    report(&measure, lead + moving, &spans, &walls);
    crossings.report(&asset, lead + moving);
    measure.culprits(&asset, CULPRITS);
    if let Some(reference) = &reference {
        reference.report();
    }
}

pub(crate) fn piece_ranges(asset: &ClothAsset) -> impl Iterator<Item = (&Piece, Range<usize>)> {
    asset.pieces.iter().scan(0, |first, piece| {
        let range = *first..*first + piece.particles.len();
        *first = range.end;
        Some((piece, range))
    })
}

fn piece_range(asset: &ClothAsset, piece: usize) -> Range<usize> {
    piece_ranges(asset)
        .nth(piece)
        .unwrap_or_else(|| usage("--watch or --look"))
        .1
}

fn astray(asset: &ClothAsset, home: &[Vec3], positions: &[Vec3]) {
    println!(
        "\nastray from the settled rest pose after coming home    mean mm   over {:.0} mm",
        ASTRAY * 1000.0
    );
    for (piece, range) in piece_ranges(asset) {
        let apart: Vec<f32> = piece
            .particles
            .iter()
            .zip(range)
            .filter(|(particle, _)| !particle.pinned)
            .map(|(_, at)| home[at].distance(positions[at]))
            .collect();
        let mean = apart.iter().sum::<f32>() / apart.len().max(1) as f32;
        let far = apart.iter().filter(|apart| **apart > ASTRAY).count();
        println!(
            "{:<44} {:8.1}   {:5.1} %",
            piece.name,
            mean * 1000.0,
            100.0 * far as f32 / apart.len().max(1) as f32
        );
    }
}

fn restyle(style: &mut Style, field: &str, value: f32) {
    match field {
        "gravity" => style.gravity = value,
        "support" => style.support = value,
        "give" => style.give = value,
        "damping" => style.damping = Curve::flat(value),
        "drag" => style.drag = value,
        "lift" => style.lift = value,
        "stretch" => style.stretch = value,
        "compression" => style.compression = value,
        "bend" => style.bend = value,
        "viscosity" => style.viscosity = value,
        "restore" => style.restore = style.restore.scaled(value),
        "pull" => style.pull = style.pull.scaled(value),
        "max_distance" => style.max_distance = style.max_distance.scaled(value),
        "backstop" => style.backstop = (value >= 0.0).then_some(value),
        "tether" => style.tether = value,
        "carried" => style.inertia.carried = value,
        "carried_rise" => style.inertia.carried_rise = value,
        "carried_turn" => style.inertia.carried_turn = value,
        "depth_carried" => style.inertia.depth_carried = value,
        "centrifugal" => style.inertia.centrifugal = value,
        "speed_limit" => style.inertia.speed_limit = value,
        "turn_limit" => style.inertia.turn_limit = value,
        "smoothing" => style.inertia.smoothing = value,
        "max_speed" => style.max_speed = value,
        "friction" => style.friction = value,
        "thickness" => style.thickness = value,
        "self_collision" => style.self_collision = value > 0.5,
        "flutter" => style.flutter.amplitude = value,
        _ => usage("--style"),
    }
}

fn describe(asset: &ClothAsset) {
    println!(
        "body: {} vertices, {} triangles, {} colliders",
        asset.body.vertices.len(),
        asset.body.surfaces().count(),
        asset.body.colliders.len()
    );
    for piece in &asset.pieces {
        let pinned = piece
            .particles
            .iter()
            .filter(|particle| particle.pinned)
            .count();
        println!(
            "piece {:<24} {:?}/{} layer {} particles {} ({} pinned) edges {} bends {} tethers {} triangles {} binds {} support {:.2} ({} whole) outside {:?} deepest {:.0} mm shortest edge {:.1} mm",
            piece.name,
            piece.kind,
            piece.preset.name(),
            piece.layer,
            piece.particles.len(),
            pinned,
            piece.edges.len(),
            piece.bends.len(),
            piece.tethers.len(),
            piece.triangles.len(),
            piece.bindings.len(),
            piece
                .particles
                .iter()
                .map(|particle| particle.support.length())
                .sum::<f32>()
                / (piece.particles.len() - pinned).max(1) as f32,
            piece
                .particles
                .iter()
                .filter(|particle| particle.support.length() > 0.999)
                .count(),
            piece.outside,
            piece
                .particles
                .iter()
                .map(|particle| particle.reach)
                .fold(0.0f32, f32::max)
                * 1000.0,
            piece
                .edges
                .iter()
                .map(|edge| edge.rest)
                .fold(f32::MAX, f32::min)
                * 1000.0,
        );
    }
}

fn draw(
    stage: &Stage,
    asset: &ClothAsset,
    (body, body_triangles): (&[Vec3], &[[u32; 3]]),
    positions: &[Vec3],
    sunk: &[Vec3],
    zoom: f32,
    looked: Option<&[Vec3]>,
) -> Picture {
    let forward = stage
        .instance
        .transform()
        .transform_vector3(stage.anatomy.forward());
    let side = Vec3::Y.cross(forward).normalize_or_zero();
    let bounds = |points: &mut dyn Iterator<Item = &Vec3>| {
        points.fold((Vec3::MAX, Vec3::MIN), |(low, high), point| {
            (low.min(*point), high.max(*point))
        })
    };
    let (low, high) = match looked {
        Some(looked) => bounds(&mut looked.iter()),
        None => bounds(&mut positions.iter().chain(body)),
    };
    let centre = 0.5 * (low + high);
    let span = (high - low).max_element().max(0.2) * 1.08 / zoom;
    let views = [(side, forward), (-forward, side), (-side, -forward)];
    let mut picture = Picture::new(views.len());
    for (slot, (right, _)) in views.into_iter().enumerate() {
        let view = View {
            right,
            up: Vec3::Y,
            centre,
            span,
        };
        picture.draw(
            slot,
            &view,
            &Surface {
                positions: body,
                triangles: body_triangles,
                colour: Picture::body_colour(),
                two_sided: true,
            },
        );
        for (index, (piece, range)) in piece_ranges(asset).enumerate() {
            let own = &positions[range];
            if piece.kind == PieceKind::Sheet {
                picture.draw(
                    slot,
                    &view,
                    &Surface {
                        positions: own,
                        triangles: &piece.triangles,
                        colour: Picture::piece_colour(index),
                        two_sided: true,
                    },
                );
            } else {
                let segments: Vec<[u32; 2]> = piece.edges.iter().map(|edge| edge.ends).collect();
                picture.strokes(slot, &view, own, &segments, Picture::piece_colour(index));
            }
        }
        picture.mark(slot, &view, sunk);
    }
    picture
}

fn report(measure: &Measure, moving: f32, spans: &BTreeMap<&'static str, f64>, walls: &[f64]) {
    println!(
        "\n time   jitter mean/worst mm  visible%  carried mm  sunk  deepest mm  in solid  stretch max/min  fastest m/s  away mm  turned"
    );
    let mut window: Vec<&FrameRecord> = Vec::new();
    for record in &measure.frames {
        window.push(record);
        let boundary = ((record.time + 1.0 / RATE) / REPORT_SPAN).floor()
            != (record.time / REPORT_SPAN).floor();
        if boundary {
            row(&format!("{:5.1}", record.time), &window);
            window.clear();
        }
    }
    let (acting, settling): (Vec<&FrameRecord>, Vec<&FrameRecord>) = measure
        .frames
        .iter()
        .partition(|record| record.time < moving);
    println!();
    row("moving ", &acting);
    row("settle ", &settling);
    println!(
        "\npiece                     kind     particles  jitter mean/worst mm  visible%  sunk/frame  deepest mm  longest  away mean/most mm  swing up-down / sideways mm/s  turned % / at end"
    );
    let frames = measure.frames.len().max(1) as f64;
    for piece in &measure.pieces {
        let observed = piece.observed.max(1) as f64;
        println!(
            "{:<25} {:<8} {:>9}  {:>8.3} / {:<8.2}  {:>7.2}  {:>10.2}  {:>10.1}  {:>7.3}  {:>7.1} / {:<7.1}  {:>7.1} / {:<7.1}  {:>6.2} / {}",
            piece.name.chars().take(25).collect::<String>(),
            format!("{:?}", piece.kind.expect("a kind")),
            piece.particles,
            piece.jitter_sum / observed * 1000.0,
            piece.jitter_worst * 1000.0,
            piece.visible as f64 / observed * 100.0,
            piece.sunk as f64 / frames,
            piece.deepest * 1000.0,
            piece.longest,
            piece.away_sum / piece.away_seen.max(1) as f64 * 1000.0,
            piece.away_most * 1000.0,
            piece.bobbing_sum / piece.swung.max(1) as f64 * 1000.0,
            piece.swaying_sum / piece.swung.max(1) as f64 * 1000.0,
            piece.turned as f64 / piece.faces.max(1) as f64 * 100.0,
            piece.turned_last,
        );
    }
    let steps = walls.len().max(1) as f64;
    let mut sorted = walls.to_vec();
    sorted.sort_by(f64::total_cmp);
    println!(
        "\nwall per step: mean {:.2} ms, median {:.2} ms, worst {:.2} ms",
        walls.iter().sum::<f64>() / steps,
        sorted[sorted.len() / 2],
        sorted.last().copied().unwrap_or(0.0)
    );
    let total: f64 = spans.values().sum();
    println!("gpu per step: {:.3} ms", total / steps);
    let mut ranked: Vec<(&&str, &f64)> = spans.iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(a.1));
    for (name, milliseconds) in ranked.into_iter().take(12) {
        println!("  {name:<16} {:.3} ms", milliseconds / steps);
    }
}

fn row(label: &str, records: &[&FrameRecord]) {
    if records.is_empty() {
        return;
    }
    let count = records.len() as f32;
    let mean = |pick: fn(&FrameRecord) -> f32| records.iter().map(|r| pick(r)).sum::<f32>() / count;
    let most =
        |pick: fn(&FrameRecord) -> f32| records.iter().map(|r| pick(r)).fold(f32::MIN, f32::max);
    println!(
        "{label}  {:>8.3} / {:<8.2}  {:>7.2}  {:>9.3}  {:>5.0}  {:>9.1}  {:>8.1}  {:>6.3} / {:<6.3}  {:>8.3}  {:>7.1}  {:>6.1}",
        mean(|r| r.jitter_mean) * 1000.0,
        most(|r| r.jitter_worst) * 1000.0,
        mean(|r| r.visible) * 100.0,
        mean(|r| r.carried_jitter) * 1000.0,
        mean(|r| r.sunk as f32),
        most(|r| r.deepest) * 1000.0,
        mean(|r| r.in_solid as f32),
        most(|r| r.longest),
        records.iter().map(|r| r.shortest).fold(f32::MAX, f32::min),
        most(|r| r.fastest),
        mean(|r| r.away) * 1000.0,
        mean(|r| r.turned as f32),
    );
}
