use rikka_renderer::Renderer;
use rikka_renderer_3d::glam::{Mat4, Vec2, Vec3, Vec4};
use rikka_renderer_3d::{
    Background, Draw, Light, MaterialDesc, MaterialId, MaterialState, ShadowQuality, Value,
};

use crate::support::{
    Shot, create, detailed_quad, encoded, frame, opaque, preset, quad, renderer, texture,
};

const MMD_LIGHT: f32 = 154.0 / 255.0;
const BASE: Vec3 = Vec3::new(0.5, 0.3, 0.2);
const AMBIENT: Vec3 = Vec3::new(0.1, 0.1, 0.1);
const SHADE: Vec3 = Vec3::new(0.2, 0.1, 0.05);
const FRAME_AMBIENT: f32 = 0.2;
const POWER: f32 = 16.0;
const LIT: Vec3 = Vec3::new(0.8, 0.0, 0.6);
const DARK: Vec3 = Vec3::new(0.866_025_4, 0.0, -0.5);
const TOP: Vec3 = Vec3::ONE;
const BOTTOM: Vec3 = Vec3::new(1.0, 1.0, 0.0);

#[derive(Clone, Copy)]
enum Sphere {
    None,
    Add(Vec3),
    Multiply(Vec3),
}

const TOON_TINT: Vec3 = Vec3::new(0.0, 1.0, 1.0);
const TOON_LIFT: Vec3 = Vec3::new(0.0, 0.0, 1.0);

fn expected(toward: Vec3, ramp: bool, retoned: bool, sphere: Sphere) -> Vec3 {
    let normal = Vec3::Z;
    let facing = normal.dot(toward);
    let material = (BASE + AMBIENT).clamp(Vec3::ZERO, Vec3::ONE);
    let (albedo, shade, added) = match sphere {
        Sphere::None => (material, SHADE, Vec3::ZERO),
        Sphere::Add(color) => (material, SHADE, color),
        Sphere::Multiply(color) => (material * color, SHADE * color, Vec3::ZERO),
    };
    let half = (toward + Vec3::Z).normalize();
    let specular = Vec3::ONE * MMD_LIGHT * normal.dot(half).max(0.001).powf(POWER);
    let step = ((facing + 0.05) / 0.1).clamp(0.0, 1.0);
    let direct = match ramp {
        true => {
            let tone = match facing > 0.0 {
                true => TOP,
                false if retoned => BOTTOM * TOON_TINT + TOON_LIFT,
                false => BOTTOM,
            };
            (albedo + added) * tone
        }
        false => shade.lerp(albedo, step) + added,
    };
    direct + specular + (albedo + added) * FRAME_AMBIENT
}

fn drawn(renderer: &mut Renderer, toward: Vec3, ramp: bool, retoned: bool, sphere: Sphere) -> Vec3 {
    let mut desc = opaque("mmd")
        .with("base_color", BASE.extend(1.0))
        .and_then(|desc| desc.with("ambient_color", AMBIENT))
        .and_then(|desc| desc.with("shade_color", SHADE))
        .and_then(|desc| desc.with("specular_color", Vec3::ONE))
        .and_then(|desc| desc.with("specular_power", POWER))
        .expect("mmd parameters");
    if ramp {
        let ramp = texture(renderer, 1, 2, |_, y| match y {
            0 => [255, 255, 255, 255],
            _ => [255, 255, 0, 255],
        });
        desc.set("toon_texture", ramp).expect("a toon ramp");
    }
    if retoned {
        desc.set("toon_texture_multiply", TOON_TINT)
            .expect("a toon scale");
        desc.set("toon_texture_add", TOON_LIFT)
            .expect("a toon lift");
    }
    let (mode, color) = match sphere {
        Sphere::None => ("none", None),
        Sphere::Add(color) => ("add", Some(color)),
        Sphere::Multiply(color) => ("multiply", Some(color)),
    };
    desc.set("sphere_mode", Value::Enum(mode.into()))
        .expect("a sphere mode");
    if let Some(color) = color {
        let texel = color.to_array().map(|channel| (channel * 255.0) as u8);
        let map = texture(renderer, 1, 1, |_, _| [texel[0], texel[1], texel[2], 255]);
        desc.set("sphere_texture", map).expect("a sphere map");
    }
    let material = create(renderer, desc);
    let plane = quad(renderer, 0.5);
    let mut frame = frame(None);
    frame
        .background(Background::Color(Vec3::ZERO))
        .ambient(Vec3::splat(FRAME_AMBIENT))
        .light(
            Light::directional(-toward)
                .intensity(1.0)
                .shadow(ShadowQuality::None),
        )
        .draw(Draw::new(plane, material));
    Shot::take(renderer, &frame).at(64, 64)
}

fn painted(renderer: &mut Renderer, color: Vec4, textures: &[(&str, Value)]) -> MaterialId {
    let mut desc =
        MaterialDesc::new(&preset("mmd")).state(MaterialState::transparent().depth(true, true));
    desc.set("base_color", color).expect("a base color");
    for (name, value) in textures {
        desc.set(name, value.clone()).expect("a texture");
    }
    create(renderer, desc)
}

fn middle(renderer: &mut Renderer, draws: impl IntoIterator<Item = Draw>) -> Vec3 {
    let mut frame = frame(None);
    frame
        .background(Background::Color(Vec3::ZERO))
        .ambient(Vec3::ONE);
    for draw in draws {
        frame.draw(draw);
    }
    Shot::take(renderer, &frame).at(64, 64)
}

#[test]
fn clear_texels_leave_what_is_drawn_behind_them_later() {
    let mut renderer = renderer();
    let plane = quad(&mut renderer, 0.5);
    let clear = texture(&mut renderer, 1, 1, |_, _| [255, 255, 255, 0]);
    let front = painted(&mut renderer, Vec4::ONE, &[("base_texture", clear)]);
    let behind = painted(&mut renderer, Vec4::new(0.0, 1.0, 0.0, 1.0), &[]);
    let drawn = middle(
        &mut renderer,
        [
            Draw::new(plane, front).order(0),
            Draw::new(plane, behind)
                .transform(Mat4::from_translation(Vec3::new(0.0, 0.0, -0.1)))
                .order(1),
        ],
    );
    assert_eq!(drawn, Vec3::new(0.0, 255.0, 0.0));
}

#[test]
fn sphere_maps_carry_opacity_only_in_the_modes_that_use_them() {
    let mut renderer = renderer();
    let plane = quad(&mut renderer, 0.5);
    for (mode, seen) in [("none", 255.0), ("add", 0.0), ("multiply", 0.0)] {
        let sphere = texture(&mut renderer, 1, 1, |_, _| [255, 255, 255, 0]);
        let material = painted(
            &mut renderer,
            Vec4::ONE,
            &[
                ("sphere_mode", Value::Enum(mode.into())),
                ("sphere_texture", sphere),
            ],
        );
        let drawn = middle(&mut renderer, [Draw::new(plane, material)]);
        assert_eq!(drawn, Vec3::splat(seen), "{mode}");
    }
}

#[test]
fn detail_textures_carry_opacity() {
    let mut renderer = renderer();
    let plane = detailed_quad(&mut renderer, 0.5, &[Vec2::splat(0.5); 4]);
    let clear = texture(&mut renderer, 1, 1, |_, _| [255, 255, 255, 0]);
    let material = painted(&mut renderer, Vec4::ONE, &[("detail_texture", clear)]);
    let drawn = middle(&mut renderer, [Draw::new(plane, material)]);
    assert_eq!(drawn, Vec3::ZERO);
}

#[test]
fn detail_multiplies_the_picture_at_the_second_uvs() {
    let mut renderer = renderer();
    let halves = [[255, 0, 0, 255], [0, 0, 255, 255]];
    for (u, expected) in [
        (0.25, Vec3::new(255.0, 0.0, 0.0)),
        (0.75, Vec3::new(0.0, 0.0, 255.0)),
    ] {
        let plane = detailed_quad(&mut renderer, 0.5, &[Vec2::new(u, 0.5); 4]);
        let detail = texture(&mut renderer, 2, 1, |x, _| halves[x as usize]);
        let material = painted(&mut renderer, Vec4::ONE, &[("detail_texture", detail)]);
        let drawn = middle(&mut renderer, [Draw::new(plane, material)]);
        assert_eq!(drawn, expected, "u {u}");
    }
}

#[test]
fn texture_tints_work_on_displayed_values() {
    let mut renderer = renderer();
    const LINEAR_HALF: u8 = 55;
    let gray = texture(&mut renderer, 1, 1, |_, _| {
        [LINEAR_HALF, LINEAR_HALF, LINEAR_HALF, 255]
    });
    let multiply = Vec3::new(0.5, 1.0, 0.0);
    let add = Vec3::new(0.1, 0.25, -0.5);
    let expected = Vec3::new(90.0, 192.0, 0.0);
    for name in ["base_texture", "detail_texture", "sphere_texture"] {
        let plane = detailed_quad(&mut renderer, 0.5, &[Vec2::splat(0.5); 4]);
        let (scale, lift) = (format!("{name}_multiply"), format!("{name}_add"));
        let material = painted(
            &mut renderer,
            Vec4::ONE,
            &[
                ("sphere_mode", Value::Enum("multiply".into())),
                (name, gray.clone()),
                (&scale, multiply.into()),
                (&lift, add.into()),
            ],
        );
        let drawn = middle(&mut renderer, [Draw::new(plane, material)]);
        assert!(
            (drawn - expected).abs().max_element() <= 1.0,
            "{name}: drew {drawn}, MMD gives {expected}"
        );
    }
}

#[test]
fn edges_fade_with_their_opacity() {
    let mut renderer = renderer();
    let plane = quad(&mut renderer, 0.5);
    let mut green = |opacity: f32| {
        let state = MaterialState::transparent()
            .depth(true, true)
            .double_sided();
        let desc = MaterialDesc::new(&preset("mmd"))
            .state(state)
            .hull()
            .with("outline_color", Vec3::Y)
            .and_then(|desc| desc.with("outline_width", 0.01))
            .and_then(|desc| desc.with("outline_opacity", opacity))
            .expect("mmd parameters");
        let material = create(&mut renderer, desc);
        middle(&mut renderer, [Draw::new(plane, material)]).y
    };
    let (full, half, none) = (green(1.0), green(0.5), green(0.0));
    assert_eq!((full, none), (255.0, 0.0));
    assert!(half > 60.0 && half < 220.0, "half an edge: {half}");
}

#[test]
fn mmd_shading_follows_the_mmd_formula() {
    let mut renderer = renderer();
    let blue = Vec3::new(0.0, 0.0, 1.0);
    let magenta = Vec3::new(1.0, 0.0, 1.0);
    let cases = [
        ("toon ramp, lit side", LIT, true, false, Sphere::None),
        ("toon ramp, shadow side", DARK, true, false, Sphere::None),
        ("retoned toon, lit side", LIT, true, true, Sphere::None),
        ("retoned toon, shadow side", DARK, true, true, Sphere::None),
        ("shade colour, lit side", LIT, false, false, Sphere::None),
        (
            "shade colour, shadow side",
            DARK,
            false,
            false,
            Sphere::None,
        ),
        (
            "multiplying sphere",
            LIT,
            true,
            false,
            Sphere::Multiply(magenta),
        ),
        (
            "adding sphere in toon shadow",
            DARK,
            true,
            false,
            Sphere::Add(blue),
        ),
        (
            "adding sphere without a toon",
            DARK,
            false,
            false,
            Sphere::Add(blue),
        ),
    ];
    for (name, toward, ramp, retoned, sphere) in cases {
        let found = drawn(&mut renderer, toward, ramp, retoned, sphere);
        let wanted = encoded(expected(toward, ramp, retoned, sphere));
        assert!(
            (found - wanted).abs().max_element() <= 2.0,
            "{name}: drew {found}, the MMD formula gives {wanted}"
        );
    }
}
