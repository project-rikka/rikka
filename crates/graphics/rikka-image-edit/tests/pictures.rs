use crate::support::{at, picture, rgba};
use rikka_image_edit::{ConvertProfile, Profile, Recipe};

#[test]
fn tile_seams_are_invisible() {
    let wide = picture(4100, 3, |x, y| {
        [(x % 251) as u8, y as u8, (x / 256) as u8, 255]
    });
    let back = rgba(&wide);
    for x in [0u32, 4094, 4095, 4096, 4097, 4099] {
        let index = ((2 * 4100 + x) * 4) as usize;
        assert_eq!(
            &back[index..index + 4],
            &[(x % 251) as u8, 2, (x / 256) as u8, 255]
        );
    }
}

#[test]
fn profile_conversion_preserves_color() {
    let red = picture(2, 2, |_, _| [255, 0, 0, 255]);
    let wide = red
        .develop(&Recipe::new().then(ConvertProfile::new(Profile::display_p3())))
        .unwrap();
    let [r, g, b, a] = at(&wide, 0, 0);
    assert!(
        r < 245 && g > 20 && b < 40 && a == 255,
        "{:?}",
        [r, g, b, a]
    );
    let back = wide
        .develop(&Recipe::new().then(ConvertProfile::new(Profile::srgb())))
        .unwrap();
    let [r, g, b, _] = at(&back, 0, 0);
    assert!(r >= 253 && g <= 2 && b <= 2, "{:?}", [r, g, b]);
}
