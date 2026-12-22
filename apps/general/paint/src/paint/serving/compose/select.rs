use paint_assistant::{Sample, SelectStep};
use paint_document::{Edit, Region, SelectionAction};

use super::{Composer, Refusal};

impl Composer<'_> {
    pub(super) fn select(&mut self, step: SelectStep) -> Result<(), Refusal> {
        self.settle()?;
        let canvas = self.area();
        let edit = match step {
            SelectStep::Shape { shape, combine } => Edit::SelectShape { shape, combine },
            SelectStep::Wand { flood, combine } => Edit::MagicWand {
                flood: self.flood(&flood, Sample::Image, None)?,
                combine,
            },
            SelectStep::Layer { layer, combine } => Edit::SelectLayer {
                layer: self.layer(layer.as_ref())?.id,
                combine,
            },
            SelectStep::All => Edit::Select {
                region: Region::rectangle(canvas),
                by: SelectionAction::All,
            },
            SelectStep::Nothing => Edit::Select {
                region: Region::default(),
                by: SelectionAction::Deselect,
            },
            SelectStep::Invert => Edit::Select {
                region: self.document.selection().inverted(canvas),
                by: SelectionAction::Invert,
            },
            SelectStep::Modify(modify) => Edit::ModifySelection(modify),
            SelectStep::Move { dx, dy } => Edit::MoveSelection { dx, dy },
        };
        self.apply(&edit)
    }
}
