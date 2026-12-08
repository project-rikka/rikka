use rikka_theme::Ground;
use rikka_types::{Rect, Size};
use shell_wallpaper::Luminance;

const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

fn black_then_white(width: u32, height: u32) -> Luminance {
    let pixels: Vec<u8> = (0..height)
        .flat_map(|_| (0..width).map(|x| if x < width / 2 { BLACK } else { WHITE }))
        .flatten()
        .collect();
    Luminance::from_rgba8(width, height, &pixels).expect("whole rows")
}

fn is_black(ground: Ground) -> bool {
    ground.brightest() < 0.01
}

fn is_white(ground: Ground) -> bool {
    ground.darkest() > 0.99
}

#[test]
fn a_region_sees_the_part_of_the_picture_shown_behind_it() {
    let luminance = black_then_white(200, 100);
    let screen = Size::new(2000.0, 1000.0);
    let ground = |region: Rect| luminance.ground(region, screen);

    assert!(is_black(ground(Rect::new(100.0, 100.0, 400.0, 400.0))));
    assert!(is_white(ground(Rect::new(1500.0, 100.0, 400.0, 400.0))));
    let across = ground(Rect::new(800.0, 100.0, 400.0, 100.0));
    assert!(across.darkest() < 0.01 && across.brightest() > 0.99);
}

#[test]
fn a_cropped_cover_maps_regions_through_the_shown_part() {
    let luminance = black_then_white(200, 100);
    let screen = Size::new(1000.0, 1000.0);

    assert!(is_black(
        luminance.ground(Rect::new(0.0, 0.0, 400.0, 1000.0), screen)
    ));
    assert!(is_white(
        luminance.ground(Rect::new(600.0, 0.0, 400.0, 1000.0), screen)
    ));
}

#[test]
fn malformed_pixels_have_no_luminance() {
    assert_eq!(Luminance::from_rgba8(2, 2, &[0; 15]), None);
    assert_eq!(Luminance::from_rgba8(0, 4, &[]), None);
}
