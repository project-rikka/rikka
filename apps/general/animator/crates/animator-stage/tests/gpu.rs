use std::sync::Arc;
use std::time::{Duration, Instant};

use animator_cast::{Clock, LoadedProp, Prop, PropTrack};
use animator_look::{Look, Name, SCREEN_MATERIAL, screen_material, shared_library};
use animator_prop::{Board, BuiltinModel, PropLevels};
use animator_screen::{Display, Fit, Source};
use animator_shader::{SharedCompiler, SharedShaders};
use animator_stage::{Capture, CaptureView, Dressing, Render, Stage, StageScene};
use rikka_physics_tailor::Quality;
use rikka_shader_graph::{Builder, Graph, GraphKind, NodeKind};
use rikka_sync::Mutex;
use rikka_types::PixelSize;
use rikka_viewport::{SceneCtx, ViewportScene};

const SIZE: u32 = 48;
const WALL: &str = "Wall";
const FILMING: &str = "Filming";
const PATIENCE: Duration = Duration::from_secs(150);

fn red() -> Graph {
    let library = shared_library();
    let mut builder = Builder::new(GraphKind::Material, library);
    let glow = builder.shader(NodeKind::Emission, [("color", [1.0, 0.0, 0.0].into())]);
    builder.output([("surface", glow.into())]);
    builder.finish().expect("a red material")
}

fn compile(shaders: &SharedShaders, compiler: &SharedCompiler, key: &str, graph: &Graph) {
    let job = shaders
        .lock()
        .request(key, 1, graph, &Arc::new(shared_library().clone()))
        .expect("a compile job");
    let compiler = compiler.get().expect("libslang loads");
    let outcome = job.run(&compiler);
    assert!(shaders.lock().finish(outcome).is_none());
}

fn item(
    name: &str,
    builtin: Option<BuiltinModel>,
    levels: PropLevels,
) -> (Prop, Option<rikka_model_gpu::Prepared>) {
    match builtin {
        Some(builtin) => {
            let LoadedProp { mut prop, prepared } = Prop::builtin(name.to_owned(), builtin, None);
            prop.motion.levels = levels;
            (prop, Some(prepared))
        }
        None => {
            let mut prop = Prop::camera(name.to_owned());
            prop.motion.levels = levels;
            (prop, None)
        }
    }
}

#[test]
fn a_board_shows_what_a_camera_item_films() {
    let mut renderer = rikka_test_renderer::renderer_3d("animator-screen-test")
        .expect("a Vulkan device for the stage");
    let shaders = SharedShaders::default();
    let compiler = SharedCompiler::default();
    let wall_graph = red();
    let screen_graph = screen_material(
        shared_library(),
        &Display {
            source: Source::Camera(FILMING.into()),
            fit: Fit::Fill,
        },
    )
    .expect("a screen material");
    compile(&shaders, &compiler, WALL, &wall_graph);
    compile(&shaders, &compiler, SCREEN_MATERIAL, &screen_graph);

    let mut look = Look::default();
    look.materials.insert(WALL.into(), Arc::new(wall_graph));
    look.materials
        .insert(SCREEN_MATERIAL.into(), Arc::new(screen_graph));
    look.slots.assign(Name::new(WALL), 0, Some(WALL.into()));
    look.slots
        .assign(Name::new("TV"), 0, Some(SCREEN_MATERIAL.into()));

    let at = |x: f32, y: f32, z: f32| PropLevels {
        x,
        y,
        z,
        fov: 50.0,
        ..PropLevels::default()
    };
    let wall = Board {
        width: 8.0,
        height: 8.0,
    };
    let props = [
        item(WALL, Some(BuiltinModel::Board(wall)), at(0.0, -2.0, -6.0)),
        item(
            "TV",
            Some(BuiltinModel::Board(Board::default())),
            at(0.0, 0.0, 0.0),
        ),
        item(FILMING, None, at(0.0, 2.0, -2.0)),
        item("Viewer", None, at(0.0, 0.45, 1.2)),
    ];
    let viewer = props[3].0.id;
    let mut stage = Stage::new(Arc::new(Mutex::new(Clock::default())), false, Quality::Low);
    let tracks: Vec<PropTrack> = props
        .into_iter()
        .map(|(prop, prepared)| {
            if let Some(prepared) = prepared {
                stage.supply_prop(prop.id, prepared);
            }
            PropTrack::new(Arc::new(prop))
        })
        .collect();
    stage.set_props(&tracks);
    stage.set_look(Arc::new(look));
    stage.look_through(Some(viewer));
    let (done, mut pictures) = tokio::sync::oneshot::channel();
    stage.capture(Capture {
        frames: vec![0],
        view: CaptureView::Free,
        size: PixelSize::new(SIZE, SIZE),
        done,
    });
    let stage = Arc::new(Mutex::new(stage));
    let render = Arc::new(Mutex::new(Render::new(
        false,
        Dressing::new(shaders, compiler),
    )));
    let mut scene = StageScene::new(&stage, &render);
    let uploads = renderer.uploads();
    let deadline = Instant::now() + PATIENCE;
    let picture = loop {
        let draft = scene.build(SceneCtx {
            gpu: renderer.gpu(),
            uploads: &uploads,
            width: SIZE,
            height: SIZE,
        });
        if let Some(draft) = draft {
            scene.record(draft, &mut renderer);
        }
        match pictures.try_recv() {
            Ok(result) => break result.expect("the capture renders").remove(0),
            Err(_) => assert!(Instant::now() < deadline, "the capture finishes in time"),
        }
    };
    let centre = ((SIZE / 2 * SIZE + SIZE / 2) * 4) as usize;
    let pixel = &picture.rgba[centre..centre + 3];
    assert!(
        pixel[0] > 180 && pixel[1] < 70 && pixel[2] < 70,
        "the board in the middle of the view shows the red wall the camera item films: {pixel:?}"
    );
}
