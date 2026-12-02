use rikka_gpu::Compute;
use rikka_picture::SharedGpu;
use rikka_test_renderer::TestRenderer;
use rikka_theme::Theme;
use rikka_theme_wallpaper::ThemeWallpaper;
use rikka_types::Color;
use rikka_ui::ImageSource;

struct Published {
    compute: Compute,
    _renderer: TestRenderer,
}

impl Drop for Published {
    fn drop(&mut self) {
        self.compute
            .wait_idle()
            .expect("the wallpaper's GPU work finishes");
    }
}

fn publish_gpu() -> Published {
    let renderer = rikka_test_renderer::compute_renderer("rikka-theme-wallpaper")
        .expect("a Vulkan 1.3 device with compute is required for these tests");
    let compute = renderer
        .gpu()
        .compute()
        .expect("the test device can run compute work");
    SharedGpu::publish_compute(compute.clone());
    Published {
        compute,
        _renderer: renderer,
    }
}

fn painted(wallpaper: ThemeWallpaper, theme: &Theme) -> u64 {
    match wallpaper.source(theme) {
        Some(ImageSource::Computed(image)) => image.id(),
        other => panic!("expected a computed picture, got {other:?}"),
    }
}

#[test]
fn one_picture_serves_every_holder_of_a_theme_and_extent() {
    let _gpu = publish_gpu();
    let wallpaper = ThemeWallpaper::new(320, 180);
    let held = wallpaper.source(&Theme::dark());
    assert!(held.is_some());

    assert_eq!(
        painted(wallpaper, &Theme::dark()),
        painted(wallpaper, &Theme::dark())
    );
    assert_ne!(
        painted(wallpaper, &Theme::dark()),
        painted(ThemeWallpaper::new(160, 90), &Theme::dark())
    );
}

#[test]
fn colours_and_variant_repaint_but_translucency_does_not() {
    let _gpu = publish_gpu();
    let wallpaper = ThemeWallpaper::new(320, 180);
    let held = wallpaper.source(&Theme::dark());
    assert!(held.is_some());
    let dark = painted(wallpaper, &Theme::dark());

    assert_eq!(dark, painted(wallpaper, &Theme::dark().glass()));
    assert_eq!(dark, painted(wallpaper, &Theme::dark().liquid()));
    assert_ne!(dark, painted(wallpaper, &Theme::light()));
    assert_ne!(
        dark,
        painted(
            wallpaper,
            &Theme::dark().with_accent(Color::rgb8(0xe8, 0x6a, 0xa8))
        )
    );
}
