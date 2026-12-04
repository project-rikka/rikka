use rikka_test_property::{Property, Source, StateMachine, check_machine};

use crate::support::{line, report};

const CAPACITY: usize = 3;

#[derive(Debug)]
enum Operation {
    Push(u8),
    Pop,
}

struct Stack {
    model: Vec<u8>,
    system: Vec<u8>,
}

impl Stack {
    fn new() -> Stack {
        Stack {
            model: Vec::new(),
            system: Vec::new(),
        }
    }
}

impl StateMachine for Stack {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        match source.bool() && !self.model.is_empty() {
            true => Operation::Pop,
            false => Operation::Push(source.int(..)),
        }
    }

    fn apply(&mut self, operation: &Operation) {
        match *operation {
            Operation::Push(value) => {
                self.model.push(value);
                if self.system.len() < CAPACITY {
                    self.system.push(value);
                }
            }
            Operation::Pop => assert_eq!(self.system.pop(), self.model.pop()),
        }
        assert_eq!(self.system.len(), self.model.len());
    }
}

#[test]
fn operations_shrink_to_the_shortest_failing_script() {
    let report = report(|| check_machine(Stack::new));
    assert_eq!(
        line(&report, "operations: "),
        "[Push(0), Push(0), Push(0), Push(0)]",
        "{report}"
    );
}

#[test]
fn step_range_bounds_the_script() {
    Property::new()
        .steps(0..=CAPACITY)
        .check_machine(Stack::new);
}
