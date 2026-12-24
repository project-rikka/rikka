use glam::Vec2;
use rikka_contact_sheet::Canvas;
use rikka_image::Image;
use rikka_rk3d::{Document, ElementRef, Image as StoredImage, Material, TextureSlot};
use rikka_types::PixelSize;

use crate::studio::Picture;
use crate::{Told, words};

const LINE: [u8; 3] = [0, 255, 160];

fn held<'a>(document: &'a Document, material: &ElementRef) -> Told<&'a Material> {
    let held = document.material(material);
    held.ok_or_else(|| format!("there is no material {material}; write owner#material"))
}

/// The image a material shows in a slot.
pub(crate) fn texture_image<'a>(
    document: &'a Document,
    material: &ElementRef,
    slot: TextureSlot,
) -> Told<Option<&'a StoredImage>> {
    let Some(texture) = held(document, material)?.textures.get(&slot) else {
        return Ok(None);
    };
    let image = texture.image.resolved(&material.scope);
    let held = document.image(&image);
    held.map(Some)
        .ok_or_else(|| format!("there is no image {image}"))
}

/// The image of a material with the edges of its UV map over it.
pub fn layout(
    document: &Document,
    material: &ElementRef,
    slot: TextureSlot,
    side: u32,
) -> Told<Picture> {
    let mut rgba = vec![48u8; (side * side * 4) as usize];
    let texture = held(document, material)?.textures.get(&slot);
    if let Some(stored) = texture_image(document, material, slot)? {
        let decoded = Image::from_bytes(&stored.bytes).map_err(words)?;
        let (width, height) = decoded.dimensions();
        let pixels = decoded.rgba8();
        for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (index as u32 % side, index as u32 / side);
            let from = (y * height / side * width + x * width / side) as usize * 4;
            pixel.copy_from_slice(&pixels[from..from + 4]);
            pixel[3] = 255;
        }
    }
    let mut canvas = Canvas::new(&mut rgba, side, side).map_err(words)?;
    let mut draw = |from: Vec2, to: Vec2| {
        let (from, to) = (from * side as f32, to * side as f32);
        let steps = from.distance(to).ceil().clamp(1.0, 8192.0);
        for step in 0..=steps as u32 {
            let at = from.lerp(to, step as f32 / steps);
            canvas.blend(at.x as i64, at.y as i64, LINE, 0.55);
        }
    };
    let mut is_shown = false;
    for (place, part) in document.parts_showing(material) {
        let mesh = &part.mesh;
        let uv = texture.and_then(|texture| texture.uv.as_ref());
        let Some(map) = mesh.uv_map_or_first(uv) else {
            continue;
        };
        let shows = part.faces_showing(&place, material);
        for face in (0..mesh.face_count()).filter(|&face| shows[face]) {
            is_shown = true;
            let corners: Vec<Vec2> = mesh
                .face_corners(face)
                .map(|corner| Vec2::new(map.values[corner].x, 1.0 - map.values[corner].y))
                .collect();
            for at in 0..corners.len() {
                draw(corners[at], corners[(at + 1) % corners.len()]);
            }
        }
    }
    match is_shown {
        true => Ok(Picture {
            size: PixelSize::new(side, side),
            rgba,
        }),
        false => Err(format!("no part with a UV map shows {material}")),
    }
}
