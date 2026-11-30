use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use futures_util::Stream;
use rikka_worker::Observable;

#[derive(Clone, Debug, Default)]
pub(crate) struct Drawn(Rc<Inner>);

#[derive(Debug, Default)]
struct Inner {
    numbers: RefCell<BTreeSet<usize>>,
    departed: Observable<()>,
}

impl Drawn {
    #[must_use]
    pub(crate) fn numbers(&self) -> BTreeSet<usize> {
        self.0.numbers.borrow().clone()
    }

    pub(crate) fn departures(&self) -> impl Stream<Item = ()> + Send + 'static + use<> {
        self.0.departed.changes()
    }

    pub(super) fn redraw(&self, numbers: impl Iterator<Item = usize> + Clone) {
        let departed = {
            let mut drawn = self.0.numbers.borrow_mut();
            if drawn.iter().copied().eq(numbers.clone()) {
                return;
            }
            let numbers: BTreeSet<usize> = numbers.collect();
            let departed = !drawn.is_subset(&numbers);
            *drawn = numbers;
            departed
        };
        if departed {
            self.0.departed.set(());
        }
    }
}
