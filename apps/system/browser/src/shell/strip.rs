use rikka_web::Session;

use crate::browser::engine_window;
use crate::peek::peeks_from;
use crate::shell::Shell;

#[derive(Clone, Debug)]
struct Placed {
    session: Session,
    gated: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Strip {
    placed: Vec<Placed>,
}

impl Strip {
    fn arrange(&mut self, wanted: Vec<Placed>, move_to: impl Fn(&Session, usize)) {
        let mut order: Vec<&Session> = self
            .placed
            .iter()
            .map(|placed| &placed.session)
            .filter(|session| wanted.iter().any(|placed| placed.session == **session))
            .collect();
        for (at, Placed { session, gated }) in wanted.iter().enumerate() {
            let before = order.iter().position(|other| *other == session);
            if before != Some(at) {
                if let Some(before) = before {
                    order.remove(before);
                }
                order.insert(at, session);
                move_to(session, at);
            }
            let known = self.placed.iter().find(|placed| placed.session == *session);
            if known.is_some_and(|placed| placed.gated) != *gated {
                session.handle_load_requests(*gated);
            }
        }
        self.placed = wanted;
    }
}

impl Shell {
    pub(crate) fn arrange_strip(&mut self) {
        let wanted: Vec<Placed> = {
            let model = self.browser.model();
            let Some(layout) = model.window(self.id).filter(|layout| !layout.little) else {
                return;
            };
            layout
                .strip()
                .into_iter()
                .filter_map(|tab| model.tab(tab))
                .filter_map(|tab_entry| {
                    Some(Placed {
                        session: tab_entry.page().view()?.clone(),
                        gated: peeks_from(tab_entry.home),
                    })
                })
                .collect()
        };
        let window = engine_window(self.id);
        self.strip.arrange(wanted, |session, at| {
            session.move_to(window, u32::try_from(at).unwrap_or(u32::MAX));
        });
    }
}
