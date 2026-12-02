use rikka_renderer::Renderer;
use rikka_renderer_3d::glam::{Vec3, Vec4};
use rikka_renderer_3d::{Draw, Figure, Head, MaterialDesc};

use crate::support::{Shot, create, frame, looked, opaque, quad, renderer, sun};

fn anime(class: &str) -> MaterialDesc {
    opaque("anime").preset(class).expect("an anime class")
}

fn procedural_face_shot(renderer: &mut Renderer, azimuth: f32, elevation: f32) -> Shot {
    let plane = quad(renderer, 1.0);
    let face = create(
        renderer,
        anime("face")
            .with("base_color", Vec4::ONE)
            .and_then(|desc| desc.with("shade_color", Vec3::splat(0.3)))
            .expect("face parameters"),
    );
    let mut frame = frame(Some(looked()));
    let figure = frame.figure(Figure {
        head: Some(Head {
            center: Vec3::new(0.0, 0.0, -0.6),
            forward: Vec3::Z,
            up: Vec3::Y,
            radius: 1.0,
        }),
        ..Figure::default()
    });
    let (azimuth, elevation) = (azimuth.to_radians(), elevation.to_radians());
    frame.light(sun(Vec3::new(
        azimuth.sin() * elevation.cos(),
        elevation.sin(),
        azimuth.cos() * elevation.cos(),
    )));
    frame.draw(Draw::new(plane, face).figure(figure));
    Shot::take(renderer, &frame)
}

#[test]
fn anime_face_shadow_sweeps_vertically_from_the_far_side() {
    let mut renderer = renderer();
    let columns = 30..98;
    let lit = |shot: &Shot, row: u32| -> Vec<bool> {
        columns.clone().map(|x| shot.at(x, row).x > 205.0).collect()
    };
    for elevation in [-50.0, 0.0, 50.0] {
        for azimuth in [-90.0, -40.0, 40.0, 90.0] {
            let shot = procedural_face_shot(&mut renderer, azimuth, elevation);
            let name = format!("light at {azimuth}°, {elevation}° up");
            let forehead = lit(&shot, 37);
            for row in [52, 95] {
                assert_eq!(
                    lit(&shot, row),
                    forehead,
                    "{name}: row {row} shades like the forehead"
                );
            }
            let shaded = forehead.iter().filter(|lit| !**lit).count();
            let far_edge = match azimuth > 0.0 {
                true => forehead.iter().take_while(|lit| !**lit).count(),
                false => forehead.iter().rev().take_while(|lit| !**lit).count(),
            };
            assert_eq!(
                shaded, far_edge,
                "{name}: the shade is one band on the far side"
            );
            match f32::abs(azimuth) < 60.0 {
                true => assert!(
                    shaded * 4 < forehead.len(),
                    "{name}: a 40° key keeps the face lit: {shaded}"
                ),
                false => assert!(
                    shaded * 3 > forehead.len() && shaded * 3 < forehead.len() * 2,
                    "{name}: a side key shades about half: {shaded} of {}",
                    forehead.len()
                ),
            }
        }
    }
}
