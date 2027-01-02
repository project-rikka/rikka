use rikka_compositor_geometry::{Logical, Point};
use rikka_compositor_types::OutputId;

use crate::desktop::Desktop;
use crate::scene_layers::SceneLayers;
use crate::tags::Tags;
use crate::target::{Hit, Target, Under};
use crate::trees::SurfaceTrees;
use crate::walk::VisitedPopup;
use crate::window::Window;

const WIRE_STEPS: f64 = 256.0;

impl<P> Desktop<P> {
    pub fn element_under(
        &self,
        trees: &impl SurfaceTrees,
        point: Point<f64, Logical>,
        around: impl FnOnce(OutputId) -> SceneLayers,
    ) -> Option<Under> {
        self.hit_under(trees, point, around).and_then(Hit::surface)
    }

    pub fn hit_under(
        &self,
        trees: &impl SurfaceTrees,
        point: Point<f64, Logical>,
        around: impl FnOnce(OutputId) -> SceneLayers,
    ) -> Option<Hit> {
        let output = self.output_at(point)?;
        self.walk_top_down(
            trees,
            output,
            around(output),
            &mut |visited: VisitedPopup| {
                if self.passive(visited.target) {
                    return None;
                }
                let shown = self.shown_at(output, visited.target, visited.location);
                trees
                    .surface_under(visited.root, point - shown)
                    .map(|(surface, local)| {
                        Hit::Surface(Under {
                            target: visited.target,
                            surface,
                            local,
                        })
                    })
                    .or_else(|| self.frame_hit(output, visited.target, point))
            },
        )
    }

    /// Where `target`, which stands at `location`, is drawn on `output` once it is aligned to the
    /// pixels there. What clients are told about the pointer counts from here.
    pub fn shown_at(
        &self,
        output: OutputId,
        target: Target,
        location: Point<i32, Logical>,
    ) -> Point<f64, Logical> {
        let window = |target| match target {
            Target::Window(window) => self.windows.get(window),
            Target::Layer(_) | Target::Popup(_) | Target::Lock(_) => None,
        };
        let drift = window(self.root_of(target)).map_or(Point::zero(), Window::drift);
        let Some(output) = self.output_record(output) else {
            return location.to_f64() + drift;
        };
        let (area, scale) = (output.geometry().loc, output.scale().factor());
        let corner = window(target).map_or(location, |window| window.geometry.loc);
        let aligned = ((corner - area).to_f64() + drift).aligned(scale)
            + (location - corner).to_f64().aligned(scale);
        let wire = |at: f64| (at * WIRE_STEPS).round() / WIRE_STEPS;
        area.to_f64() + Point::new(wire(aligned.x), wire(aligned.y))
    }

    fn frame_hit(
        &self,
        output: OutputId,
        target: Target,
        point: Point<f64, Logical>,
    ) -> Option<Hit> {
        let Target::Window(id) = target else {
            return None;
        };
        let window = self.windows.get(id)?;
        let frame = window.frame;
        if frame.is_none() {
            return None;
        }
        let shown = self.shown_at(output, target, window.geometry.loc);
        let point = point - (shown - window.geometry.loc.to_f64());
        let reached = frame.reached(window.geometry).to_f64();
        let content = window.content().to_f64();
        (reached.contains(point) && !content.contains(point)).then(|| Hit::Frame {
            window: id,
            local: point - window.geometry.loc.to_f64(),
        })
    }

    fn passive(&self, target: Target) -> bool {
        let Target::Window(window) = target else {
            return false;
        };
        self.windows
            .get(window)
            .is_some_and(|window| window.tags().contains(Tags::PASSIVE))
    }
}
