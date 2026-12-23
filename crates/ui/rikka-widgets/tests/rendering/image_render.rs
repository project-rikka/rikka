use crate::common;

use std::sync::Arc;
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::common::{UNCOVERED, renderer};
#[cfg(unix)]
use rikka_picture::{ImportedFrame, ImportedPlane, Lease};
use rikka_renderer::Scene;
use rikka_test_renderer::TestRenderer;
use rikka_theme::Theme;
use rikka_types::Size;
use rikka_ui::*;
use rikka_ui_host::ImageCache;
use rikka_widgets::*;

const VIEW: u32 = 64;

fn pixel(pixels: &[u8], x: usize, y: usize) -> (u8, u8, u8, u8) {
    common::pixel(pixels, VIEW as usize, x, y)
}

fn blue_pixels() -> Arc<[u8]> {
    Arc::from([0, 0, 255, 255].repeat(4))
}

#[derive(State)]
struct Wall {
    pixels: Arc<[u8]>,
}

fn wall_view(wall: &Wall) -> Element {
    image(ImageSource::Rgba {
        width: 2,
        height: 2,
        pixels: Arc::clone(&wall.pixels),
    })
    .width(Length::px(VIEW as f32))
    .height(Length::px(VIEW as f32))
    .build()
}

#[test]
fn committed_image_draws_then_stays_cached() {
    let mut renderer = renderer();
    let mut target = renderer.create_target(VIEW, VIEW).unwrap();
    let mut scene = Scene::new();
    let mut cache = ImageCache::new();

    let mut ui = TypedUi::new(
        Wall {
            pixels: blue_pixels(),
        },
        wall_view,
        Theme::dark(),
    );
    ui.set_background(Some(UNCOVERED));
    ui.set_viewport(Size::new(VIEW as f32, VIEW as f32), 1.0);
    let now = Instant::now();

    ui.render(
        Rendering::new(&mut scene)
            .with_time(now)
            .resolving(&mut cache.resolver()),
    );
    renderer.draw(&mut scene, &mut target).unwrap();
    let px = renderer.read_pixels(&mut target).unwrap();
    assert_eq!(
        pixel(&px, 32, 32),
        (255, 0, 0, 255),
        "unresolved image drew over background"
    );
    assert!(cache.is_loading(), "pixels not pending upload");

    let mut settled_keys = Vec::new();
    let mut updated = Vec::new();
    cache.commit(&renderer, &mut settled_keys, &mut updated);
    assert_eq!(settled_keys.len(), 1, "upload not finished");
    assert!(!cache.is_loading());
    ui.request_frame();
    ui.render(
        Rendering::new(&mut scene)
            .with_time(now)
            .resolving(&mut cache.resolver()),
    );
    let out = renderer.draw(&mut scene, &mut target).unwrap();
    assert!(out.rendered());
    let px = renderer.read_pixels(&mut target).unwrap();
    assert_eq!(
        pixel(&px, 32, 32),
        (0, 0, 255, 255),
        "uploaded image does not cover background"
    );

    ui.update(|_| {});
    assert!(ui.needs_render());
    ui.render(
        Rendering::new(&mut scene)
            .with_time(now)
            .resolving(&mut cache.resolver()),
    );
    let out = renderer.draw(&mut scene, &mut target).unwrap();
    assert!(!out.rendered(), "unchanged image damaged scene");
}

#[derive(State)]
struct Profile {
    picture: Option<ImageSource>,
}

fn profile_view(profile: &Profile) -> Element {
    avatar("Yaji")
        .extent(VIEW as f32)
        .picture(profile.picture.clone())
        .build()
}

#[test]
fn an_avatar_shows_its_initials_only_while_it_has_no_picture() {
    let transparent = ImageSource::Rgba {
        width: 2,
        height: 2,
        pixels: Arc::from([0; 16]),
    };
    let broken = ImageSource::Bytes(Arc::from(b"not a picture at all".to_vec()));
    for (picture, covers) in [(transparent, true), (broken, false)] {
        let mut renderer = renderer();
        let mut target = renderer.create_target(VIEW, VIEW).unwrap();
        let mut scene = Scene::new();
        let mut cache = ImageCache::new();
        let mut ui = TypedUi::new(
            Profile {
                picture: Some(picture),
            },
            profile_view,
            Theme::dark(),
        );
        ui.set_background(Some(UNCOVERED));
        ui.set_viewport(Size::new(VIEW as f32, VIEW as f32), 1.0);
        let start = Instant::now();
        let mut bare_after = |renderer: &mut TestRenderer,
                              ui: &mut TypedUi<Profile>,
                              cache: &mut ImageCache,
                              seconds: u64| {
            ui.render(
                Rendering::new(&mut scene)
                    .with_time(start + Duration::from_secs(seconds))
                    .resolving(&mut cache.resolver()),
            );
            renderer.draw(&mut scene, &mut target).unwrap();
            renderer
                .read_pixels(&mut target)
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| *pixel == [255, 0, 0, 255])
        };

        assert!(
            !bare_after(&mut renderer, &mut ui, &mut cache, 0),
            "no initials at first"
        );

        let mut settled = Vec::new();
        let mut updated = Vec::new();
        while cache.is_loading() {
            cache.commit(&renderer, &mut settled, &mut updated);
        }
        ui.images_arrived(&settled, false);
        assert!(
            !bare_after(&mut renderer, &mut ui, &mut cache, 1),
            "initials left before the picture faded in"
        );
        assert_eq!(
            bare_after(&mut renderer, &mut ui, &mut cache, 3),
            covers,
            "initials behind a settled picture"
        );

        ui.update(|profile| profile.picture = None);
        assert!(
            !bare_after(&mut renderer, &mut ui, &mut cache, 4),
            "initials did not return with the picture gone"
        );
    }
}

#[test]
fn hidden_images_stay_only_within_the_off_screen_budget() {
    for (keeping, kept) in [(usize::MAX, true), (0, false)] {
        let renderer = renderer();
        let mut cache = ImageCache::keeping(keeping);
        let source = ImageSource::Rgba {
            width: 2,
            height: 2,
            pixels: blue_pixels(),
        };
        let mut settled = Vec::new();
        let mut updated = Vec::new();

        assert!(cache.resolver().resolve(&source).is_none());
        cache.commit(&renderer, &mut settled, &mut updated);
        assert!(cache.resolver().resolve(&source).is_some(), "not uploaded");

        cache.shown(std::iter::empty());
        cache.commit(&renderer, &mut settled, &mut updated);
        assert!(
            !cache.has_work(),
            "budget {keeping}: work left after evicting"
        );
        assert_eq!(
            cache.resolver().resolve(&source).is_some(),
            kept,
            "budget {keeping}"
        );
    }
}

#[test]
fn a_still_feed_keeps_its_texture_exactly_as_long_as_it_is_held() {
    let renderer = renderer();
    let mut cache = ImageCache::keeping(0);
    let source = ImageSource::Feed(Feed::still(2, 2, blue_pixels().to_vec()));
    let mut settled = Vec::new();
    let mut updated = Vec::new();

    assert!(cache.resolver().resolve(&source).is_none());
    cache.commit(&renderer, &mut settled, &mut updated);
    assert_eq!(settled, vec![source.key()], "upload not reported");

    cache.shown(std::iter::empty());
    cache.commit(&renderer, &mut settled, &mut updated);
    assert!(
        cache.resolver().resolve(&source).is_some(),
        "a hidden picture whose pixels are gone was evicted"
    );

    cache.shown(std::iter::empty());
    drop(source);
    cache.commit(&renderer, &mut settled, &mut updated);
    assert!(!cache.has_work(), "a dropped picture kept its texture");
}

#[cfg(unix)]
#[test]
fn a_frame_given_while_hidden_waits_to_be_shown() {
    let renderer = renderer();
    let mut cache = ImageCache::keeping(0);
    let released = Arc::new(AtomicBool::new(false));
    let picture = ImportedBuffer::new();
    let source = ImageSource::Imported(picture.clone());
    let mut settled = Vec::new();
    let mut updated = Vec::new();

    assert!(cache.resolver().resolve(&source).is_none());
    cache.commit(&renderer, &mut settled, &mut updated);
    cache.shown(std::iter::empty());
    let lease = Lease::new().on_released({
        let released = Arc::clone(&released);
        move || released.store(true, Ordering::Release)
    });
    picture.show(ImportedFrame {
        buffer: 1,
        width: 2,
        height: 2,
        fourcc: u32::from_le_bytes(*b"AB24"),
        modifier: 0,
        planes: vec![ImportedPlane {
            fd: std::fs::File::open("/dev/null").unwrap().into(),
            offset: 0,
            stride: 8,
        }],
        lease: Some(lease),
        damage: None,
        pulse: None,
    });
    cache.commit(&renderer, &mut settled, &mut updated);

    assert!(!cache.has_work(), "a superseded frame was kept");
    assert!(
        !released.load(Ordering::Acquire),
        "a frame nobody saw was given back"
    );
}

#[test]
fn a_reduced_picture_uploads_no_larger_than_asked() {
    let renderer = renderer();
    let mut cache = ImageCache::new();
    let mut picture = Vec::from(*b"P6 64 32 255\n");
    picture.extend([0, 0, 255].repeat(64 * 32));
    let source = ImageSource::Bytes(Arc::from(picture)).no_larger_than(16);
    let mut settled = Vec::new();
    let mut updated = Vec::new();

    assert!(cache.resolver().resolve(&source).is_none());
    while cache.is_loading() {
        cache.commit(&renderer, &mut settled, &mut updated);
    }

    let texture = cache.resolver().resolve(&source).expect("decoded");
    assert_eq!(renderer.uploads().extent(texture), Some([16, 8]));
}

#[test]
fn undecodable_image_settles() {
    let renderer = renderer();
    let mut cache = ImageCache::new();
    let broken = ImageSource::Bytes(Arc::from(b"not a picture at all".to_vec()));

    assert!(cache.resolver().resolve(&broken).is_none());

    let mut settled = Vec::new();
    let mut updated = Vec::new();
    while cache.is_loading() {
        cache.commit(&renderer, &mut settled, &mut updated);
    }

    assert_eq!(
        settled,
        vec![broken.key()],
        "broken image not reported as settled"
    );
    assert!(updated.is_empty());
}
