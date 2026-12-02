use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use shell_kit::Feed;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Decision {
    #[default]
    Pending,
    Made(Option<String>),
}

type Listener = Box<dyn Fn(Option<&str>)>;

#[derive(Clone, Default)]
pub struct ShownOn(Rc<Shared>);

#[derive(Default)]
struct Shared {
    decisions: Feed<HashMap<String, Decision>>,
    listeners: RefCell<Vec<Listener>>,
}

impl ShownOn {
    #[must_use]
    pub fn on(&self, output: &str) -> Decision {
        self.0
            .decisions
            .with(|shown| shown.get(output).cloned().unwrap_or_default())
    }

    pub fn on_made(&self, listener: impl Fn(Option<&str>) + 'static) {
        self.0.listeners.borrow_mut().push(Box::new(listener));
    }

    pub(super) fn decide(&self, output: &str, decision: Decision) {
        let mut changed = false;
        self.0.decisions.alter(|shown| {
            let before = shown.insert(output.to_owned(), decision.clone());
            changed = before.as_ref() != Some(&decision);
            changed
        });
        if let (true, Decision::Made(wallpaper)) = (changed, &decision) {
            for listener in self.0.listeners.borrow().iter() {
                listener(wallpaper.as_deref());
            }
        }
    }
}

impl std::fmt::Debug for ShownOn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShownOn")
            .field("listeners", &self.0.listeners.borrow().len())
            .finish_non_exhaustive()
    }
}
