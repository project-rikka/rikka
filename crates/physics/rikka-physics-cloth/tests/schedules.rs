use std::sync::Arc;

use crate::support::{sample, sheet_asset};
use glam::{Mat4, Vec3};
use rikka_model_core::{Instance, Model};
use rikka_physics_cloth::{Cloth, FigureId, Inputs, Traced};
use rikka_physics_tailor::{ClothAsset, Curve, PieceKind, Style};

const APART: f32 = 25.0;

struct Scene {
    builder: fn() -> Cloth,
    assets: Vec<(Arc<ClothAsset>, Option<Style>)>,
    frames: u32,
    pose: Box<dyn Fn(u32, usize) -> Instance>,
}

type Steps = Vec<Vec<Traced>>;

#[derive(Default)]
struct Run {
    particles: Vec<Vec<u32>>,
    traced: Steps,
}

fn run(scene: &Scene, decoy: bool, tracing: bool) -> Run {
    let mut cloth = (scene.builder)();
    cloth.set_tracing(tracing);
    let mut figures: Vec<FigureId> = scene
        .assets
        .iter()
        .map(|(asset, style)| match style {
            Some(style) => cloth.add_styled_figure(Arc::clone(asset), [style.clone()]),
            None => cloth.add_figure(Arc::clone(asset)),
        })
        .collect::<Result<_, _>>()
        .expect("figures");
    let primaries = figures.len();
    if decoy {
        let (asset, style) = &scene.assets[0];
        figures.push(
            match style {
                Some(style) => cloth.add_styled_figure(Arc::clone(asset), [style.clone()]),
                None => cloth.add_figure(Arc::clone(asset)),
            }
            .expect("a decoy"),
        );
    }
    let mut run = Run::default();
    for frame in 0..scene.frames {
        let instances: Vec<Instance> = (0..figures.len())
            .map(|index| {
                let mut instance = (scene.pose)(frame, index.min(primaries - 1));
                if index >= primaries {
                    let moved =
                        Mat4::from_translation(Vec3::new(APART, 0.0, APART)) * instance.transform();
                    instance.set_transform(moved);
                }
                instance
            })
            .collect();
        let inputs = figures
            .iter()
            .zip(&instances)
            .fold(Inputs::new(), |inputs, (&figure, instance)| {
                inputs.figure(figure, instance)
            });
        cloth
            .advance(f64::from(frame) / f64::from(cloth.rate()), &inputs)
            .expect("a step");
        if tracing {
            let traced = cloth.trace().expect("a trace");
            run.traced.push(
                traced
                    .into_iter()
                    .filter(|traced| {
                        traced
                            .figure
                            .is_some_and(|figure| figures[..primaries].contains(&figure))
                    })
                    .collect(),
            );
        } else {
            run.particles.push(
                figures[..primaries]
                    .iter()
                    .flat_map(|&figure| crate::support::bits(&mut cloth, figure))
                    .collect(),
            );
        }
    }
    run
}

fn first_difference(expected: &Steps, actual: &Steps) -> Option<String> {
    for (step, (left, right)) in expected.iter().zip(actual).enumerate() {
        if left.len() != right.len() {
            return Some(format!(
                "step {step} traced {} buffers, then {}",
                left.len(),
                right.len()
            ));
        }
        if let Some((was, now)) = left.iter().zip(right).find(|(was, now)| was != now) {
            return Some(format!(
                "step {step}, round {} substep {:?}: {:?} {} after {} first differs ({:016x} then {:016x})",
                was.round, was.substep, was.figure, was.buffer, was.pass, was.hash, now.hash
            ));
        }
    }
    None
}

fn reproduces(name: &str, scene: &Scene) {
    let alone = run(scene, false, false).particles;
    let beside_decoy = run(scene, true, false).particles;
    let Some(step) = (0..alone.len()).find(|&step| alone[step] != beside_decoy[step]) else {
        return;
    };
    let traced = run(scene, false, true).traced;
    assert!(traced.iter().all(|step| !step.is_empty()));
    let pass = first_difference(&traced, &run(scene, true, true).traced)
        .unwrap_or_else(|| "no traced buffer differs when traced".to_owned());
    panic!("{name}: beside a decoy the particles of step {step} differ; {pass}");
}

fn dancing(model: &Arc<Model>, frame: u32, offset: Vec3) -> Instance {
    let mut instance = sample::dance(model);
    instance.seek(frame as f32 / 60.0);
    instance.set_transform(Mat4::from_translation(offset));
    instance
}

#[test]
fn folding_sheet_is_deterministic_across_schedules() {
    let (model, asset) = sheet_asset(14, 20, 0.02, PieceKind::Sheet);
    let style = Style {
        self_collision: true,
        thickness: 0.004,
        damping: Curve::flat(0.05),
        ..crate::support::style()
    };
    let scene = Scene {
        builder: || crate::support::cloth(Cloth::builder().floor(0.0)),
        assets: vec![(asset, Some(style))],
        frames: 150,
        pose: Box::new(move |frame, _| {
            let lowered = (frame as f32 / 60.0).min(1.0);
            let sideways = 0.08 * (frame as f32 / 30.0).sin() * lowered;
            let mut instance = Instance::new(Arc::clone(&model));
            instance.set_transform(Mat4::from_translation(Vec3::new(
                sideways,
                0.42 - 0.38 * lowered,
                0.0,
            )));
            instance
        }),
    };
    reproduces("fold", &scene);
}

#[test]
fn dance_is_deterministic_across_schedules() {
    let model = sample::miku();
    let scene = Scene {
        builder: || crate::support::cloth(Cloth::builder()),
        assets: vec![(sample::asset(&model), None)],
        frames: 20,
        pose: Box::new(move |frame, _| dancing(&model, frame, Vec3::ZERO)),
    };
    reproduces("dance", &scene);
}
