mod indicator;
mod meters;
mod panel;
mod parts;
mod shelf;
mod typing;
mod usage;
mod weather;

use std::rc::Rc;

pub(crate) use indicator::Indicator;
pub(crate) use meters::{Monitor, Readout};
pub(crate) use panel::{Drawer, view as panel};
pub(crate) use rikka_settings::session::appearance::Indicator as Kind;
pub(crate) use shelf::Shelf;
pub(crate) use typing::Typing;
pub(crate) use usage::Usage;
pub(crate) use weather::Outlook;

pub(crate) struct Indicators {
    pub(crate) outlook: Outlook,
    pub(crate) readouts: Vec<Readout>,
    pub(crate) typing: Typing,
    pub(crate) usage: Usage,
}

#[must_use]
pub(crate) fn all(indicators: Indicators) -> Vec<Rc<dyn Indicator>> {
    let Indicators {
        outlook,
        readouts,
        typing,
        usage,
    } = indicators;
    let mut all: Vec<Rc<dyn Indicator>> = vec![Rc::new(outlook)];
    all.extend(
        readouts
            .into_iter()
            .map(|readout| Rc::new(readout) as Rc<dyn Indicator>),
    );
    all.push(Rc::new(typing));
    all.push(Rc::new(usage));
    all
}
