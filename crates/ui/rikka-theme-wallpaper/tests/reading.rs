use rikka_theme::Theme;
use rikka_theme_wallpaper::ThemeWallpaper;

use crate::support::publish_gpu;

#[test]
fn a_painting_reads_back_at_its_extent_in_the_theme_s_brightness() {
    let _gpu = publish_gpu();
    let wallpaper = ThemeWallpaper::new(64, 36);
    let mean = |theme: &Theme| {
        let pixels = wallpaper
            .painting(theme)
            .read_rgba8()
            .expect("the painting reads back");
        assert_eq!(pixels.len(), 64 * 36 * 4);
        let total: u64 = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| &pixel[..3])
            .map(|channel| u64::from(*channel))
            .sum();
        total / (64 * 36 * 3)
    };

    assert!(mean(&Theme::light()) > 128);
    assert!(mean(&Theme::dark()) < 128);
}
