use paint_assistant::HistoryOrder;
use paint_document::Edit;
use rikka_tool::Reply;

use super::{Answer, Paint, PendingReply, reply};
use crate::action;

impl Paint {
    pub(super) fn note_seen(&mut self, tab: u64) {
        if let Some(view) = self
            .tabs
            .iter()
            .find(|candidate| candidate.id() == tab)
            .map(|tab| tab.history_view().clone())
        {
            self.seen.insert(tab, view);
        }
    }

    pub(super) fn news(&self, index: usize) -> Option<String> {
        let tab = &self.tabs[index];
        let seen = self.seen.get(&tab.id())?;
        let now = tab.history_view();
        let held = &seen.actions;
        let kept = (0..held.len())
            .map(|dropped| &held[dropped..])
            .find(|held| now.actions.starts_with(held))
            .map_or_else(
                || {
                    held.iter()
                        .zip(now.actions.iter())
                        .take_while(|(held, now)| held == now)
                        .count()
                },
                <[_]>::len,
            );
        let made: Vec<String> = now.actions[kept..]
            .iter()
            .map(|done| format!("\"{}\"", action::name(done)))
            .collect();
        if !made.is_empty() {
            return Some(format!(
                "Since your last call the person made: {}.",
                made.join(", ")
            ));
        }
        (now.current != seen.current).then(|| {
            format!(
                "Since your last call the person went to history entry {}, \"{}\".",
                now.current,
                action::name(&now.actions[now.current])
            )
        })
    }

    pub(super) fn travel(&mut self, index: usize, order: HistoryOrder, answer: Answer) {
        let history_view = match self.loaded(index) {
            Ok(tab) => tab.history_view().clone(),
            Err(refusal) => return reply(answer, Err(refusal)),
        };
        let (current, last) = (history_view.current, history_view.actions.len() - 1);
        let target = match order {
            HistoryOrder::List => {
                let saved = history_view
                    .saved
                    .map(|saved| format!(", saved at {saved}"))
                    .unwrap_or_default();
                let entries: String = history_view
                    .actions
                    .iter()
                    .enumerate()
                    .map(|(at, done)| {
                        let mark = if at == current { "*" } else { "" };
                        format!("\n{at}{mark} {}", action::name(done))
                    })
                    .collect();
                let text = format!(
                    "History of \"{}\", oldest first (* current{saved}):{entries}",
                    self.handle(index)
                );
                return reply(answer, Ok(Reply::new(text)));
            }
            HistoryOrder::Undo(steps) => current.saturating_sub(steps as usize),
            HistoryOrder::Redo(steps) => (current + steps as usize).min(last),
            HistoryOrder::Revisit(target) => {
                if target > last {
                    return reply(
                        answer,
                        Err(format!(
                            "there is no entry {target}; the history runs 0–{last}"
                        )),
                    );
                }
                target
            }
        };
        if target == current {
            let message = match order {
                HistoryOrder::Undo(_) => "there is nothing to undo".to_owned(),
                HistoryOrder::Redo(_) => "there is nothing to redo".to_owned(),
                _ => format!("the document is already at entry {current}"),
            };
            return reply(answer, Err(message));
        }
        if let Err(refusal) = self.editable(index) {
            return reply(answer, Err(refusal));
        }
        let tab = &mut self.tabs[index];
        let id = tab.id();
        match tab.errand(Edit::Revisit(target)) {
            Some(generation) => self.wait(id, PendingReply::Travel { generation }, answer),
            None => reply(answer, Err("the document has no worker".to_owned())),
        }
    }
}
