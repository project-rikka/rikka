use std::thread;
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(2);
const LONGEST: usize = 1024;
const STACK_PER_BYTE: usize = 256 << 10;
const DEFINITIONS: [&str; 3] = ["\\", "=>", ":"];

#[derive(Debug, Default)]
pub struct Sums {
    context: fend_core::Context,
}

impl Sums {
    pub fn answer(&mut self, sum: &str, is_unwanted: impl Fn() -> bool + Sync) -> Option<String> {
        let defines = DEFINITIONS.iter().any(|sign| sum.contains(sign));
        if defines || sum.len() > LONGEST {
            return None;
        }
        let interrupt = Interrupt {
            deadline: Instant::now() + DEADLINE,
            is_unwanted,
        };
        let context = &mut self.context;
        thread::scope(|scope| {
            thread::Builder::new()
                .name("rikka-launcher-sum".to_owned())
                .stack_size(sum.len().max(1) * STACK_PER_BYTE)
                .spawn_scoped(scope, || evaluated(sum, context, &interrupt))
                .ok()?
                .join()
                .ok()?
        })
    }
}

fn evaluated(
    sum: &str,
    context: &mut fend_core::Context,
    interrupt: &impl fend_core::Interrupt,
) -> Option<String> {
    let answer = fend_core::evaluate_with_interrupt(sum, context, interrupt).ok()?;
    if answer.output_is_empty() {
        return None;
    }
    let result = answer.get_main_result().trim().to_owned();
    (!result.is_empty() && result != sum.trim()).then_some(result)
}

struct Interrupt<F> {
    deadline: Instant,
    is_unwanted: F,
}

impl<F: Fn() -> bool + Sync> fend_core::Interrupt for Interrupt<F> {
    fn should_interrupt(&self) -> bool {
        (self.is_unwanted)() || Instant::now() >= self.deadline
    }
}
