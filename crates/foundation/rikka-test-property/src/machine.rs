use std::fmt::Debug;

use crate::source::Source;

pub trait StateMachine {
    type Operation: Debug;

    fn operation(&self, source: &mut Source) -> Self::Operation;

    fn apply(&mut self, operation: &Self::Operation);
}
