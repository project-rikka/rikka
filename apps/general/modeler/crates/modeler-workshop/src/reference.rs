use std::sync::Arc;

use glam::{Quat, Vec2, Vec3};
use modeler_assistant::ReferenceOrder;
use modeler_figure::worn;
use modeler_project::{Anchor, Reference};
use rikka_model::Bounds;
use rikka_tool::Reply;

use crate::workshop::Desk;
use crate::{Told, listed, place, words};

/// About where a figure stands, for a model that shows nothing yet.
const FIGURE: Bounds = Bounds {
    min: Vec3::new(-0.5, 0.0, -0.5),
    max: Vec3::new(0.5, 1.6, 0.5),
};

impl Desk {
    pub(crate) fn hang(&mut self, order: ReferenceOrder) -> Told<Reply> {
        let key = order.reference;
        let author = self.author;
        let project = self.project()?;
        let document = Arc::clone(project.document());
        let mut references = (**project.references()).clone();
        if order.remove {
            references
                .remove(&key)
                .ok_or_else(|| format!("there is no reference \"{key}\""))?;
            let name = format!("Take down {key}");
            self.project_mut()?
                .change(name, author, (*document).clone(), references)
                .map_err(words)?;
            self.show();
            return Ok(Reply::new(format!("Took {key} down.")));
        }
        let known = references.get(&key);
        let bytes: Arc<[u8]> = match (&order.path, known) {
            (Some(path), _) => std::fs::read(path)
                .map_err(|error| format!("failed to read {}: {error}", path.display()))?
                .into(),
            (None, Some(known)) => Arc::clone(&known.bytes),
            (None, None) => {
                return Err(format!(
                    "\"{key}\" is new and needs `path`; hung are {}",
                    listed(references.keys())
                ));
            }
        };
        let turn = match (order.from, known) {
            (Some(from), _) => from.turn(),
            (None, Some(known)) => known.view.turn,
            (None, None) => Quat::IDENTITY,
        };
        let name = match (&order.path, known) {
            (Some(path), _) => path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            (None, Some(known)) => known.name.clone(),
            (None, None) => key.to_string(),
        };
        let anchors = order.anchors.map(|anchors| {
            anchors.map(|anchor| Anchor {
                pixel: Vec2::from(anchor.pixel),
                at: Vec3::from(anchor.at),
            })
        });
        let surfaces = worn(&document, document.info.default_outfit.as_ref()).map_err(words)?;
        let worn = Bounds::from_points(
            surfaces
                .iter()
                .flat_map(|surface| surface.positions.iter().copied()),
        );
        let around = match worn.is_empty() {
            true => FIGURE,
            false => worn,
        };
        let reference = Reference::new(name, bytes, turn, anchors, around).map_err(words)?;
        let ([width, height], view) = (reference.size, reference.view);
        let text = format!(
            "Hung {key}: {width}×{height} px, {:.3} × {:.3} m around {}; one pixel is {:.2} mm.",
            view.width,
            view.height,
            place(view.center),
            view.height / height as f32 * 1000.0
        );
        references.insert(key.clone(), reference);
        self.project_mut()?
            .change(
                format!("Hang {key}"),
                author,
                (*document).clone(),
                references,
            )
            .map_err(words)?;
        self.show();
        Ok(Reply::new(text))
    }
}
