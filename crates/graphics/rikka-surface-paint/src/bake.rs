use std::collections::{BTreeMap, BTreeSet};

use bytemuck::{Pod, Zeroable};
use rikka_gpu::{Compute, ComputeBuffer, ComputeImage, Dispatch, ImageFormat, Kernel};
use rikka_rk3d::{Document, ElementRef, Paint, PaintNode, Scope, TextureSlot};

use crate::canvas::Canvas;
use crate::drawing::Area;
use crate::error::{Error, Result};
use crate::margin::{Margin, mean};
use crate::program::{Program, Slot, Watcher};
use crate::sample::Pixels;
use crate::texels::{Texel, Texels};

const WORKGROUP: u32 = 64;
const BAND: usize = 1 << 20;

/// The pictures a painting made, one for each output.
pub type Images = BTreeMap<TextureSlot, Painted>;

/// A square picture of eight bits a channel, with its opacity apart.
#[derive(Clone, PartialEq, Eq)]
pub struct Painted {
    pub size: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Painted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Painted")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Push {
    texels: u64,
    nodes: u64,
    data: u64,
    outputs: u64,
    pixels: u64,
    texel_count: u32,
    node_count: u32,
    output_count: u32,
    stride: u32,
}

/// A painting ready to run on the GPU.
pub(crate) struct Kiln {
    compute: Compute,
    kernel: Kernel,
    program: Program,
    pictures: BTreeMap<ElementRef, ComputeImage>,
    nodes: ComputeBuffer,
    data: ComputeBuffer,
    outputs: ComputeBuffer,
}

impl Kiln {
    pub(crate) fn new(
        canvas: &Canvas,
        compute: &Compute,
        document: &Document,
        home: &Scope,
        paint: &Paint,
        given: Option<(&ElementRef, u32, &[[u8; 4]])>,
    ) -> Result<Kiln> {
        let pictures = pictures(compute, document, home, paint, given)?;
        let slots = pictures
            .iter()
            .map(|(name, picture)| {
                let slot = Slot {
                    picture: picture.slot(),
                    extent: picture.extent(),
                };
                (name.clone(), slot)
            })
            .collect();
        let program = Program::new(paint, canvas, &slots)?;
        Ok(Kiln {
            kernel: compute.kernel(shaders_surface_paint::PAINT_COMP)?,
            nodes: compute.constants(bytemuck::cast_slice(&program.nodes))?,
            data: compute.constants(bytemuck::cast_slice(&program.data))?,
            outputs: compute.constants(bytemuck::cast_slice(&program.outputs))?,
            compute: compute.clone(),
            program,
            pictures,
        })
    }

    pub(crate) fn watchers(&self) -> &[Watcher] {
        &self.program.watchers
    }

    /// Changes pieces of a picture the painting reads.
    pub(crate) fn redraw(&self, image: &ElementRef, pieces: &[(Area, Vec<u8>)]) -> Result<()> {
        if let Some(picture) = self.pictures.get(image) {
            let mut batch = self.compute.batch();
            for (area, rgba) in pieces {
                batch.upload(picture, area.origin, area.extent, rgba);
            }
            batch.submit()?;
        }
        Ok(())
    }

    /// The color of every texel, one list for each output.
    pub(crate) fn fire(&self, texels: &[Texel]) -> Result<Vec<Vec<[u8; 4]>>> {
        let program = &self.program;
        let mut results: Vec<Vec<[u8; 4]>> =
            vec![Vec::with_capacity(texels.len()); program.outputs.len()];
        for band in texels.chunks(BAND) {
            let surface = self.compute.constants(bytemuck::cast_slice(band))?;
            let bytes = band.len() * 4 * program.outputs.len();
            let pixels = self.compute.buffer(bytes as u64)?;
            let groups = (band.len() as u32).div_ceil(WORKGROUP);
            let across = groups.min(self.compute.widest_launch());
            let push = Push {
                texels: surface.address(),
                nodes: self.nodes.address(),
                data: self.data.address(),
                outputs: self.outputs.address(),
                pixels: pixels.address(),
                texel_count: band.len() as u32,
                node_count: program.nodes.len() as u32,
                output_count: program.outputs.len() as u32,
                stride: across * WORKGROUP,
            };
            let mut dispatch = Dispatch::new([across, groups.div_ceil(across), 1])
                .reads_buffer(&surface)
                .reads_buffer(&self.nodes)
                .reads_buffer(&self.data)
                .reads_buffer(&self.outputs)
                .writes_buffer(&pixels)
                .push(bytemuck::bytes_of(&push));
            for picture in self.pictures.values() {
                dispatch = dispatch.reads(picture);
            }
            let mut batch = self.compute.batch();
            batch.dispatch(&self.kernel, dispatch);
            let download = batch.download_buffer(&pixels);
            batch.submit()?;
            let painted = download.wait()?;
            let painted: &[[u8; 4]] = bytemuck::cast_slice(&painted[..bytes]);
            for (result, painted) in results.iter_mut().zip(painted.chunks(band.len())) {
                result.extend_from_slice(painted);
            }
        }
        Ok(results)
    }
}

impl Canvas {
    /// Runs the painting. `home` is where the material lives, which its image names start from.
    pub fn bake(
        &self,
        compute: &Compute,
        document: &Document,
        home: &Scope,
        paint: &Paint,
    ) -> Result<Images> {
        let kiln = Kiln::new(self, compute, document, home, paint, None)?;
        let mut texels = Texels::new(self, paint.size);
        texels.look(self, kiln.watchers());
        let margin = Margin::new(&texels.places, paint.size);
        let results = kiln.fire(&texels.texels)?;
        Ok(paint
            .outputs
            .keys()
            .zip(results)
            .map(|(slot, painted)| {
                let painted = Painted {
                    size: paint.size,
                    rgba: spread(&texels, &margin, &painted, paint.size).into_flattened(),
                };
                (*slot, painted)
            })
            .collect())
    }
}

/// A whole image from the colors of its painted texels.
pub(crate) fn spread(
    texels: &Texels,
    margin: &Margin,
    painted: &[[u8; 4]],
    size: u32,
) -> Vec<[u8; 4]> {
    let mut pixels = vec![[0; 4]; size as usize * size as usize];
    for (&place, pixel) in texels.places.iter().zip(painted) {
        pixels[place as usize] = *pixel;
    }
    let far = mean(&pixels, &texels.places);
    margin.fill(&mut pixels, far);
    pixels
}

/// An image of the document as pixels.
pub(crate) struct Decoded {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<[u8; 4]>,
}

impl Decoded {
    pub(crate) fn pixels(&self) -> Pixels<'_> {
        Pixels {
            width: self.width,
            height: self.height,
            rgba: &self.rgba,
        }
    }

    /// One color all over.
    pub(crate) fn is_plain(&self) -> bool {
        self.rgba.iter().all(|pixel| *pixel == self.rgba[0])
    }
}

pub(crate) fn decoded(document: &Document, home: &Scope, name: &ElementRef) -> Result<Decoded> {
    let bad = |reason: String| Error::BadImage {
        image: name.clone(),
        reason,
    };
    let image = document
        .image(&name.resolved(home))
        .ok_or_else(|| bad("the document does not hold it".to_owned()))?;
    let decoded = rikka_image::read(&image.bytes[..])
        .decode()
        .map_err(|error| bad(error.to_string()))?;
    Ok(Decoded {
        width: decoded.width(),
        height: decoded.height(),
        rgba: decoded.rgba8().as_chunks::<4>().0.to_vec(),
    })
}

fn pictures(
    compute: &Compute,
    document: &Document,
    home: &Scope,
    paint: &Paint,
    given: Option<(&ElementRef, u32, &[[u8; 4]])>,
) -> Result<BTreeMap<ElementRef, ComputeImage>> {
    let mut pictures = BTreeMap::new();
    let mut upload = |name: &ElementRef, extent: [u32; 2], rgba: &[u8]| -> Result<()> {
        let picture = compute.image(extent[0], extent[1], ImageFormat::Rgba8)?;
        let mut batch = compute.batch();
        batch.upload(&picture, [0, 0], extent, rgba);
        batch.submit()?;
        pictures.insert(name.clone(), picture);
        Ok(())
    };
    let names: BTreeSet<&ElementRef> = paint.nodes.values().filter_map(PaintNode::image).collect();
    for name in names {
        match given {
            Some((image, size, rgba)) if image == name => {
                upload(name, [size; 2], rgba.as_flattened())?;
            }
            _ => {
                let held = decoded(document, home, name)?;
                upload(name, [held.width, held.height], held.rgba.as_flattened())?;
            }
        }
    }
    Ok(pictures)
}
