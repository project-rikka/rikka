use paint_assistant::{Change, EditOrder};
use rikka_figure::Lettering;

use super::compose::compose;
use super::{Answer, Paint, PendingReply, reply};
use crate::tab::Composition;

impl Paint {
    pub(super) fn change(&mut self, index: usize, order: EditOrder, answer: Answer) {
        let chosen = match self.editable(index) {
            Ok(tab) => tab.active_layer().map(|layer| layer.id),
            Err(refusal) => return reply(answer, Err(refusal)),
        };
        let EditOrder { name, steps, view } = order;
        let lists = steps
            .iter()
            .any(|step| matches!(step.change, Change::Layer(_)));
        let reshapes = steps.iter().any(|step| step.change.reshapes());
        let composition = Composition::new(name.clone(), move |document| {
            compose(document, steps, chosen, &Lettering::default().font)
        });
        let tab = &mut self.tabs[index];
        let id = tab.id();
        match tab.compose(composition, reshapes) {
            Some(generation) => self.wait(
                id,
                PendingReply::Change {
                    generation,
                    name,
                    lists,
                    view,
                },
                answer,
            ),
            None => reply(
                answer,
                Err("the document has no worker to change it".to_owned()),
            ),
        }
    }
}
