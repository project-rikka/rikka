use std::fmt::Debug;

use rikka_ui::{State, Tracked};

pub trait Route: Clone + PartialEq + Debug + 'static {
    fn home() -> Self;

    fn same_page(&self, other: &Self) -> bool;
}

#[derive(State)]
pub struct Navigation<R: Route> {
    stack: Tracked<Vec<R>>,
}

impl<R: Route> Navigation<R> {
    #[must_use]
    pub fn new() -> Navigation<R> {
        Navigation {
            stack: Tracked::new(vec![R::home()]),
        }
    }

    pub fn top(&self) -> &R {
        self.stack.last().expect("the stack always keeps its root")
    }

    pub fn root_route(&self) -> &R {
        self.stack.first().expect("the stack always keeps its root")
    }

    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    pub fn can_go_back(&self) -> bool {
        self.stack.len() > 1
    }

    pub fn root(&mut self, route: R) {
        self.stack.set(vec![route]);
    }

    pub fn push(&mut self, route: R) {
        if self.top() == &route {
            return;
        }
        if self.top().same_page(&route) {
            self.retab(route);
            return;
        }
        self.stack.push(route);
    }

    pub fn retab(&mut self, route: R) {
        if let Some(top) = self.stack.last_mut() {
            *top = route;
        }
    }

    pub fn back(&mut self) -> bool {
        if self.stack.len() <= 1 {
            return false;
        }
        self.stack.pop();
        true
    }
}

impl<R: Route> Default for Navigation<R> {
    fn default() -> Navigation<R> {
        Navigation::new()
    }
}

impl<R: Route> Debug for Navigation<R> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Navigation")
            .field("stack", &*self.stack)
            .finish()
    }
}
