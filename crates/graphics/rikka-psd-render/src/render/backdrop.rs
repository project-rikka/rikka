use rikka_psd::{Error, Node, NodePath, Rect, Result};

use super::{Knockouts, Renderer, shallow_backdrop, unit_head};
use crate::raster::Raster;

/// The canvas as drawn just before one layer, kept so the layer can be re-rendered without
/// drawing everything beneath it again.
///
/// Rendering over a backdrop gives exactly the pixels of a full render as long as the document
/// differs from the one the backdrop was taken from only in that layer's pixels and bounds; when
/// the layer is no longer where it was, [`Renderer::render_over`] renders everything.
#[derive(Debug)]
pub struct Backdrop {
    layer: NodePath,
    clipping: bool,
    size: (u32, u32),
    kept: Option<Kept>,
}

#[derive(Debug)]
struct Kept {
    through: Vec<usize>,
    resume: usize,
    canvas: Raster,
    background: Option<Raster>,
    shallow: Vec<Option<Raster>>,
}

impl Backdrop {
    #[must_use]
    pub fn layer(&self) -> &NodePath {
        &self.layer
    }

    fn fits(&self, renderer: &Renderer<'_>) -> bool {
        let document = renderer.document;
        (document.width, document.height) == self.size
            && matches!(
                document.node(&self.layer),
                Some(Node::Layer(record)) if record.clipping == self.clipping
            )
    }
}

impl Renderer<'_> {
    pub fn backdrop(&self, layer: &NodePath) -> Result<Backdrop> {
        let document = self.document;
        let Some(Node::Layer(record)) = document.node(layer) else {
            return Err(Error::NoPlace);
        };
        let mut through = Vec::with_capacity(layer.parent().len());
        let mut siblings = document.layers.as_slice();
        for &index in layer.parent() {
            if !self.draws_through(siblings, index)? {
                break;
            }
            through.push(index);
            let Node::Group(group) = &siblings[index] else {
                unreachable!("a node on the way to a layer is a group");
            };
            siblings = &group.children;
        }
        let at = layer.parent().get(through.len()).copied();
        let resume = unit_head(siblings, at.unwrap_or(layer.index()));
        let below_background = through.is_empty() && resume == 0;
        Ok(Backdrop {
            layer: layer.clone(),
            clipping: record.clipping,
            size: (document.width, document.height),
            kept: match below_background {
                true => None,
                false => Some(self.keep(through, resume)?),
            },
        })
    }

    pub fn render_over(&self, backdrop: &Backdrop) -> Result<Raster> {
        let Some(kept) = backdrop.kept.as_ref().filter(|_| backdrop.fits(self)) else {
            return self.render();
        };
        let mut canvas = kept.canvas.clone();
        let empty = Raster::new(canvas.bounds, canvas.channels);
        self.resume(&self.document.layers, 0, kept, &mut canvas, &empty, &empty)?;
        Ok(canvas)
    }

    pub(crate) fn render_band_over(&self, backdrop: &Backdrop, band: Rect) -> Result<Raster> {
        let Some(kept) = backdrop.kept.as_ref().filter(|_| backdrop.fits(self)) else {
            return self.render_region(band);
        };
        let banded = Kept {
            through: kept.through.clone(),
            resume: kept.resume,
            canvas: kept.canvas.region(band),
            background: kept.background.as_ref().map(|raster| raster.region(band)),
            shallow: kept
                .shallow
                .iter()
                .map(|raster| raster.as_ref().map(|raster| raster.region(band)))
                .collect(),
        };
        let mut canvas = banded.canvas.clone();
        let empty = Raster::new(band, canvas.channels);
        self.resume(
            &self.document.layers,
            0,
            &banded,
            &mut canvas,
            &empty,
            &empty,
        )?;
        Ok(canvas)
    }

    fn keep(&self, through: Vec<usize>, resume: usize) -> Result<Kept> {
        let channels = self.paint.space.channels();
        let empty = Raster::new(self.bounds(), channels);
        let background = self.background(&self.document.layers, &empty)?;
        let deep = background.as_ref().unwrap_or(&empty);
        let mut canvas = Raster::new(self.bounds(), channels);
        let mut shallow: Vec<Option<Raster>> = Vec::with_capacity(through.len());
        let mut siblings = self.document.layers.as_slice();
        for &index in &through {
            let initial = shallow.iter().rev().flatten().next().unwrap_or(&empty);
            let knockouts = Knockouts {
                initial,
                deep,
                adjustment_clip: None,
            };
            self.draw_units(siblings, 0..index, &mut canvas, &knockouts)?;
            let Node::Group(group) = &siblings[index] else {
                unreachable!("a group passing through is a group");
            };
            shallow.push(shallow_backdrop(group, &canvas));
            siblings = &group.children;
        }
        let knockouts = Knockouts {
            initial: shallow.iter().rev().flatten().next().unwrap_or(&empty),
            deep,
            adjustment_clip: None,
        };
        self.draw_units(siblings, 0..resume, &mut canvas, &knockouts)?;
        Ok(Kept {
            through,
            resume,
            canvas,
            background,
            shallow,
        })
    }

    fn resume(
        &self,
        siblings: &[Node],
        depth: usize,
        kept: &Kept,
        canvas: &mut Raster,
        initial: &Raster,
        empty: &Raster,
    ) -> Result<()> {
        let knockouts = Knockouts {
            initial,
            deep: kept.background.as_ref().unwrap_or(empty),
            adjustment_clip: None,
        };
        let Some(&index) = kept.through.get(depth) else {
            return self.draw_units(siblings, kept.resume..siblings.len(), canvas, &knockouts);
        };
        let Node::Group(group) = &siblings[index] else {
            unreachable!("a group passing through is a group");
        };
        let inner = kept.shallow[depth].as_ref().unwrap_or(initial);
        self.resume(&group.children, depth + 1, kept, canvas, inner, empty)?;
        self.draw_units(siblings, index + 1..siblings.len(), canvas, &knockouts)
    }
}
