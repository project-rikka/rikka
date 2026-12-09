use std::f32::consts::TAU;
use std::sync::Arc;

use crate::support::{Curtain, Look};
use glam::{Mat4, Vec3};
use rikka_model_core::Instance;
use rikka_physics::{
    BakeView, EmitterShape, EmitterState, FigureKey, FigureMotion, FluidBuilder, Launch, Layout,
    LiquidEmitter, Playback, SceneFrame, SceneSource,
};
use rikka_physics_liquid::Preset;
use rikka_physics_tailor::Wind;

const LAST: u32 = 30;
const CURTAIN: FigureKey = FigureKey(2);

struct Sway {
    layout: Layout,
    emitters: Vec<LiquidEmitter>,
    rates: Vec<(u32, f32)>,
}

impl Sway {
    fn pouring(curtain: &Curtain, rates: &[(u32, f32)]) -> Arc<dyn SceneSource> {
        let fluid = FluidBuilder::default()
            .radius(0.006)
            .capacity(20_000)
            .floor(0.0);
        Arc::new(Sway {
            layout: Layout::new(fluid).drying(1.0 / 30.0).figure_with_cloth(
                CURTAIN,
                Arc::clone(&curtain.model),
                Arc::clone(&curtain.asset),
            ),
            emitters: vec![LiquidEmitter {
                id: 1,
                liquid: Preset::Water.liquid(),
                region: None,
            }],
            rates: rates.to_vec(),
        })
    }

    fn rate_at(&self, step: u32) -> f32 {
        self.rates
            .iter()
            .rev()
            .find(|(from, _)| *from <= step)
            .map_or(0.0, |(_, rate)| *rate)
    }
}

impl SceneSource for Sway {
    fn layout(&self) -> &Layout {
        &self.layout
    }

    fn emitters(&self) -> &[LiquidEmitter] {
        &self.emitters
    }

    fn pose(&self, time: f32, figures: &mut [Instance], _: &mut [FigureMotion]) {
        let sway = 0.08 * (TAU * time).sin();
        for instance in figures {
            instance.set_transform(Mat4::from_translation(Vec3::new(sway, 0.0, 0.0)));
            instance.refresh();
        }
    }

    fn emitter_states(&self, step: u32, _: &[Instance]) -> Vec<EmitterState> {
        vec![EmitterState {
            id: 1,
            shape: EmitterShape::Stream { radius: 0.02 },
            enabled: true,
            rate: self.rate_at(step),
            volume: 0.0,
            launch: Some(Launch {
                position: Vec3::new(0.0, 0.55, 0.25),
                velocity: Some(Vec3::new(0.0, 0.0, -1.5)),
            }),
            bursts: 0,
        }]
    }

    fn wind(&self, time: f32) -> Wind {
        Wind {
            direction: Vec3::X,
            speed: 1.0 + time,
            turbulence: 0.3,
            gust: 0.2,
        }
    }
}

fn hung() -> Curtain {
    crate::support::curtain(8, 8, 0.04, 0.6)
}

#[test]
fn cloth_bake_matches_direct_run_and_recomputes_edits() {
    let compute = crate::support::compute();
    let (bake, notify) = crate::support::start(&compute);
    bake.set_target_step(LAST);
    let curtain = hung();
    let steady = Sway::pouring(&curtain, &[(0, 0.2e-3)]);
    bake.set_source(Arc::clone(&steady), Some(0));
    crate::support::baked(&bake, &notify, LAST);

    let look = |scene_frame: &SceneFrame| crate::support::look(&compute, scene_frame, CURTAIN);
    let mut display = BakeView::default();
    let steps = [4, 17, LAST];
    let viewed: Vec<Look> = steps
        .iter()
        .map(|step| look(&crate::support::shown(&compute, &bake, &mut display, *step)))
        .collect();
    assert!(
        viewed
            .iter()
            .all(|scene_frame| scene_frame.cloth.len() == 1),
        "the curtain is draped"
    );
    assert!(
        viewed.windows(2).all(|pair| pair[0].cloth != pair[1].cloth),
        "the curtain sways"
    );
    assert!(
        viewed
            .windows(2)
            .all(|pair| pair[0].particles.len() < pair[1].particles.len()),
        "the stream keeps pouring"
    );
    assert_eq!(
        viewed,
        crate::support::simulated(&compute, &steady, &steps, look)
    );

    let faster = Sway::pouring(&curtain, &[(0, 0.2e-3), (20, 0.6e-3)]);
    bake.set_source(Arc::clone(&faster), Some(20));
    crate::support::baked(&bake, &notify, LAST);
    let early = look(&crate::support::shown(&compute, &bake, &mut display, 17));
    let late = look(&crate::support::shown(&compute, &bake, &mut display, LAST));
    assert_eq!(early, viewed[1], "steps before the edit are kept");
    assert!(
        late.particles.len() > viewed[2].particles.len(),
        "the edit pours faster"
    );
    assert_eq!(
        vec![early, late],
        crate::support::simulated(&compute, &faster, &[17, LAST], look)
    );
}

#[test]
fn simulated_playback_matches_baked() {
    let compute = crate::support::compute();
    let (bake, notify) = crate::support::start(&compute);
    bake.set_target_step(LAST);
    let curtain = hung();
    let source = Sway::pouring(&curtain, &[(0, 0.2e-3)]);
    bake.set_source(Arc::clone(&source), Some(0));
    crate::support::baked(&bake, &notify, LAST);

    let mut viewport = Playback::baked(bake);
    let mut export = Playback::simulated();
    for step in 0..=LAST {
        let observe = |playback: &mut Playback| {
            let scene_frame = playback
                .frame(&compute, &source, step)
                .expect("simulated frame")
                .expect("a liquid to draw");
            crate::support::look(&compute, &scene_frame, CURTAIN)
        };
        assert_eq!(observe(&mut viewport), observe(&mut export), "step {step}");
    }
}
