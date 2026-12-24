use std::sync::Arc;

use modeler_assistant::Edit;
use modeler_check::Finding;
use modeler_edit::{Sight, Supplies, apply};
use rikka_tool::Reply;

use crate::Told;
use crate::difference::difference;
use crate::workshop::Desk;

const MOST_FINDINGS: usize = 12;
const WORSE: f32 = 1.25;

fn is_known(before: &[Finding], finding: &Finding) -> bool {
    before.iter().any(|known| {
        (known.kind, &known.place, &known.against)
            == (finding.kind, &finding.place, &finding.against)
            && finding.amount <= known.amount * WORSE
    })
}

impl Desk {
    pub(crate) fn edit(&mut self, order: Edit) -> Told<Reply> {
        let before = self.document()?;
        let known = self.findings()?;
        let references = self.project()?.references();
        let supplies = Supplies {
            references: references
                .iter()
                .map(|(key, reference)| {
                    let sight = Sight {
                        bytes: Arc::clone(&reference.bytes),
                        view: reference.view,
                    };
                    (key.clone(), sight)
                })
                .collect(),
        };
        let applied =
            apply(&before, &order.steps, &supplies).map_err(|refusal| match refusal.step {
                Some(step) => format!(
                    "Nothing was changed. Step {} ({}): {}",
                    step + 1,
                    order.steps[step].name(),
                    refusal.reason
                ),
                None => format!("Nothing was changed: {}", refusal.reason),
            })?;
        if !self.keep(&order.name, applied.document, &[&before])? {
            return Ok(Reply::new("Nothing changed: the model is as it was."));
        }
        let after = self.document()?;
        let mut text = format!(
            "Done: \"{}\".\n{}",
            order.name,
            difference(&before, &after)?
        );
        for note in &applied.notes {
            text.push('\n');
            text.push_str(note);
        }
        let now = self.findings()?;
        let new: Vec<String> = now
            .iter()
            .filter(|finding| !is_known(&known, finding))
            .map(|finding| format!("- {finding}"))
            .collect();
        if !new.is_empty() {
            let more = new.len().saturating_sub(MOST_FINDINGS);
            text.push_str("\nNew problems:\n");
            text.push_str(&new[..new.len() - more].join("\n"));
            if more > 0 {
                text.push_str(&format!("\n- and {more} more"));
            }
        }
        let reply = Reply::new(text.clone());
        let Some(view) = order.view else {
            return Ok(reply);
        };
        Ok(match self.view(&view) {
            Ok(shown) => shown.prefaced(&format!("{text}\n")),
            Err(reason) => reply.appended(&format!("\nIt is not shown: {reason}.")),
        })
    }
}
