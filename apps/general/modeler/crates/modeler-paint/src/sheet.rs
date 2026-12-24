use std::collections::BTreeMap;

use rikka_image::Png;
use rikka_rk3d::{Document, ElementRef, ImageFormat, Key, Paint, PaintNode, Scope, TextureSlot};
use rikka_surface_paint::digest;

use crate::{Told, words};

/// A layer as it was drawn, with the images the painting came to.
pub struct Sheet {
    pub(crate) material: ElementRef,
    pub(crate) layer: Key,
    pub(crate) size: u32,
    pub(crate) drawn: Vec<[u8; 4]>,
    pub(crate) outputs: BTreeMap<TextureSlot, Vec<[u8; 4]>>,
}

impl std::fmt::Debug for Sheet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sheet")
            .field("material", &self.material)
            .field("layer", &self.layer)
            .finish_non_exhaustive()
    }
}

fn encoded(size: u32, pixels: &[[u8; 4]]) -> Told<Vec<u8>> {
    rikka_image::Image::from_rgba8(size, size, pixels.as_flattened().to_vec())
        .and_then(|image| image.encode(Png))
        .map_err(words)
}

pub(crate) fn paint_of<'a>(document: &'a Document, material: &ElementRef) -> Told<&'a Paint> {
    let held = document.material(material);
    held.and_then(|held| held.paint.as_deref())
        .ok_or_else(|| format!("{material} is not painted"))
}

fn put(document: &mut Document, home: &Scope, image: &ElementRef, png: Vec<u8>) -> Told<()> {
    let image = image.resolved(home);
    let held = document.image_mut(&image);
    let held = held.ok_or_else(|| format!("there is no image {image}"))?;
    held.bytes = png.into();
    held.format = ImageFormat::Png;
    Ok(())
}

impl Sheet {
    /// The document with this layer in it. Its images are finished as long as nothing but the
    /// layer differs from the document that was painted on.
    pub fn put_into(&self, document: &Document) -> Told<Document> {
        let mut document = document.clone();
        let home = self.material.scope.clone();
        let paint = paint_of(&document, &self.material)?.clone();
        let Some(PaintNode::Image { image, .. }) = paint.nodes.get(&self.layer) else {
            return Err(format!("the layer {} is gone", self.layer));
        };
        let finished = digest(&document, &self.material, &home, &paint).map_err(words)?;
        let was_finished = paint.baked == Some(finished);
        let drawn = encoded(self.size, &self.drawn)?;
        put(&mut document, &home, image, drawn)?;
        if !was_finished {
            return Ok(document);
        }
        let textures = document
            .material(&self.material)
            .map(|held| held.textures.clone())
            .unwrap_or_default();
        let mut written: BTreeMap<ElementRef, &Key> = BTreeMap::new();
        for (slot, pixels) in &self.outputs {
            if let (Some(texture), Some(node)) = (textures.get(slot), paint.outputs.get(slot))
                && written.insert(texture.image.clone(), node) != Some(node)
            {
                let png = encoded(self.size, pixels)?;
                put(&mut document, &home, &texture.image, png)?;
            }
        }
        let finished = digest(&document, &self.material, &home, &paint).map_err(words)?;
        let material = document.material_mut(&self.material);
        if let Some(paint) = material.and_then(|held| held.paint.as_mut()) {
            paint.baked = Some(finished);
        }
        Ok(document)
    }
}
