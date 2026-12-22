use paint_assistant::AdjustStep;
use rikka_image_edit::Recipe;

use super::{Composer, Refusal, refused};

impl Composer<'_> {
    pub(super) fn adjust(&mut self, step: AdjustStep) -> Result<(), Refusal> {
        let layer = self.paintable(step.layer.as_ref())?;
        let (width, height) = self.size();
        let mask = match &step.mask {
            Some(mask) => Some(mask.mask(width, height).map_err(refused)?),
            None => self.selection_mask()?,
        };
        let recipe = step
            .recipe
            .steps()
            .iter()
            .map(|step| match &mask {
                Some(mask) => step.clone().masked(mask.clone()),
                None => step.clone(),
            })
            .fold(Recipe::new(), Recipe::then);
        self.develop(layer, &recipe)
    }
}
