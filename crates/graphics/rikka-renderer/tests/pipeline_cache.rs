use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;

use rikka_renderer::{Node, Scene};
use rikka_types::{Color, Rect};
use rikka_watch::{Reach, Watcher};

const HEADER_SIZE: usize = 32;

const APP: &str = "rikka-pipeline-cache-test";

const PATIENCE: Duration = Duration::from_secs(30);

fn scratch_home() -> (PathBuf, PathBuf) {
    let home = std::env::temp_dir().join(format!("rikka-pipeline-cache-{}", std::process::id()));
    let directory = home.join("rikka").join("renderer").join(APP);
    std::fs::create_dir_all(&directory).expect("a scratch cache home");
    unsafe { std::env::set_var("XDG_CACHE_HOME", &home) };
    (home, directory)
}

fn draw_and_save() {
    let mut renderer = rikka_test_renderer::renderer(APP)
        .expect("a Vulkan 1.3 device is required for these tests");
    let mut target = renderer.create_target(64, 64).expect("an offscreen target");
    let mut scene = Scene::new();
    scene.set_background(Color::rgb(0.2, 0.4, 0.6));
    scene.insert(Node::rect(Rect::new(8.0, 8.0, 32.0, 32.0)).fill(Color::rgb(1.0, 0.5, 0.0)));
    let out = renderer
        .draw(&mut scene, &mut target)
        .expect("the scene draws");
    assert!(out.rendered());
    renderer
        .gpu()
        .save_pipeline_cache()
        .expect("the pipeline cache saves");
}

fn saved_caches(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("pipelines-") && name.ends_with(".bin"))
        })
        .collect()
}

#[test]
fn pipeline_cache_is_saved_once_builds_settle() {
    rikka_test_renderer::init_tracing();
    let (home, directory) = scratch_home();
    let (changed, changes) = channel();
    let watcher = Watcher::spawn(move |_| {
        let _ = changed.send(());
    })
    .expect("a file watcher");
    watcher
        .watch(&directory, Reach::Contents)
        .expect("the cache folder is watched");

    let renderer = rikka_test_renderer::renderer(APP)
        .expect("a Vulkan 1.3 device is required for these tests");
    while saved_caches(&directory).is_empty() {
        changes
            .recv_timeout(PATIENCE)
            .expect("the cache is saved while the renderer lives");
    }

    drop(renderer);
    std::fs::remove_dir_all(&home).expect("the scratch cache home is removed");
}

#[test]
fn pipeline_cache_persists_across_renderers() {
    rikka_test_renderer::init_tracing();
    let (home, directory) = scratch_home();

    draw_and_save();
    let [cache] = saved_caches(&directory)
        .try_into()
        .unwrap_or_else(|found: Vec<PathBuf>| {
            panic!(
                "expected one pipeline cache under {}, found {found:?}",
                directory.display()
            )
        });
    let saved = std::fs::read(&cache).expect("the saved cache reads");
    assert!(
        saved.len() >= HEADER_SIZE,
        "the saved cache holds at least its header"
    );
    let header_size = u32::from_le_bytes(saved[0..4].try_into().expect("four bytes")) as usize;
    let version = u32::from_le_bytes(saved[4..8].try_into().expect("four bytes"));
    assert!((HEADER_SIZE..=saved.len()).contains(&header_size));
    assert_eq!(version, 1, "the cache carries a version-one header");

    draw_and_save();
    assert_eq!(
        saved_caches(&directory),
        vec![cache.clone()],
        "a second renderer reuses the same cache file"
    );
    let reread = std::fs::read(&cache).expect("the cache still reads");
    assert!(
        reread.len() >= saved.len(),
        "restoring the cache keeps what was saved"
    );

    std::fs::remove_dir_all(&home).expect("the scratch cache home is removed");
}
