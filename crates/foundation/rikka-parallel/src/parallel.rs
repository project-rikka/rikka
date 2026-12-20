use std::ops::Range;

use rikka_sync::Mutex;

use crate::Threads;
use crate::nesting::is_inside;
use crate::pool::join_all;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parallel {
    threads: Option<Threads>,
    grain: usize,
}

impl Default for Parallel {
    fn default() -> Parallel {
        Parallel::new()
    }
}

impl Parallel {
    #[must_use]
    pub const fn new() -> Parallel {
        Parallel {
            threads: None,
            grain: 1,
        }
    }

    #[must_use]
    pub const fn threads(self, threads: Threads) -> Parallel {
        Parallel {
            threads: Some(threads),
            ..self
        }
    }

    #[must_use]
    pub const fn grain(self, grain: usize) -> Parallel {
        Parallel {
            grain: if grain == 0 { 1 } else { grain },
            ..self
        }
    }

    #[must_use]
    pub fn ranges(&self, len: usize) -> Vec<Range<usize>> {
        let workers = self.workers(len);
        let chunk = len.div_ceil(workers).max(1);
        (0..workers)
            .map(|index| (index * chunk).min(len)..((index + 1) * chunk).min(len))
            .filter(|range| !range.is_empty() || len == 0)
            .collect()
    }

    pub fn map_ranges<R: Send>(
        &self,
        ranges: &[Range<usize>],
        work: impl Fn(Range<usize>) -> R + Sync,
    ) -> Vec<R> {
        match ranges {
            [] => Vec::new(),
            [only] => vec![work(only.clone())],
            _ => {
                let slots: Vec<Mutex<Option<R>>> =
                    ranges.iter().map(|_| Mutex::new(None)).collect();
                join_all(ranges.len(), &|index| {
                    let result = work(ranges[index].clone());
                    *slots[index].lock() = Some(result);
                });
                filled(slots)
            }
        }
    }

    pub fn map_chunks<R: Send>(
        &self,
        len: usize,
        work: impl Fn(Range<usize>) -> R + Sync,
    ) -> Vec<R> {
        self.map_ranges(&self.ranges(len), work)
    }

    pub fn concat_chunks<T: Send>(
        &self,
        len: usize,
        work: impl Fn(Range<usize>) -> Vec<T> + Sync,
    ) -> Vec<T> {
        let mut parts = self.map_chunks(len, work);
        if parts.len() == 1 {
            return parts.swap_remove(0);
        }
        let mut output = Vec::with_capacity(parts.iter().map(Vec::len).sum());
        for part in parts {
            output.extend(part);
        }
        output
    }

    pub fn collect<T: Send>(&self, len: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
        self.concat_chunks(len, |range| range.map(&work).collect())
    }

    pub fn split_mut<T: Send>(
        &self,
        output: &mut [T],
        ranges: &[Range<usize>],
        work: impl Fn(usize, &mut [T]) + Sync,
    ) {
        let mut pieces: Vec<Mutex<Option<&mut [T]>>> = Vec::with_capacity(ranges.len());
        let mut rest = output;
        for range in ranges {
            let (piece, tail) = rest.split_at_mut(range.len());
            pieces.push(Mutex::new(Some(piece)));
            rest = tail;
        }
        if let [only] = pieces.as_mut_slice() {
            if let Some(piece) = only.get_mut().take() {
                work(0, piece);
            }
            return;
        }
        join_all(pieces.len(), &|index| {
            if let Some(piece) = pieces[index].lock().take() {
                work(index, piece);
            }
        });
    }

    pub fn fill<T: Send>(&self, output: &mut [T], work: impl Fn(usize, &mut T) + Sync) {
        let ranges = self.ranges(output.len());
        self.split_mut(output, &ranges, |chunk, piece| {
            for (index, slot) in ranges[chunk].clone().zip(piece) {
                work(index, slot);
            }
        });
    }

    pub fn map<I, R>(&self, items: I, work: impl Fn(I::Item) -> R + Sync) -> Vec<R>
    where
        I: IntoIterator,
        I::IntoIter: ExactSizeIterator + Send,
        R: Send,
    {
        self.map_with(items, || (), |(), item| work(item))
    }

    pub fn map_with<I, S, R>(
        &self,
        items: I,
        state: impl Fn() -> S + Sync,
        work: impl Fn(&mut S, I::Item) -> R + Sync,
    ) -> Vec<R>
    where
        I: IntoIterator,
        I::IntoIter: ExactSizeIterator + Send,
        R: Send,
    {
        let items = items.into_iter();
        let len = items.len();
        let workers = self.workers(len);
        if workers == 1 {
            let mut state = state();
            return items.map(|item| work(&mut state, item)).collect();
        }
        let queue = Mutex::new(items.enumerate());
        let slots: Vec<Mutex<Option<R>>> = (0..len).map(|_| Mutex::new(None)).collect();
        join_all(workers, &|_| {
            let mut state = state();
            loop {
                let claimed = queue.lock().next();
                let Some((index, item)) = claimed else {
                    break;
                };
                let result = work(&mut state, item);
                *slots[index].lock() = Some(result);
            }
        });
        filled(slots)
    }

    fn workers(&self, len: usize) -> usize {
        if is_inside() {
            return 1;
        }
        let threads = self.threads.unwrap_or_else(Threads::available);
        threads.get().min(len / self.grain).max(1)
    }
}

fn filled<R>(slots: Vec<Mutex<Option<R>>>) -> Vec<R> {
    slots
        .into_iter()
        .map(|slot| slot.into_inner().expect("every share ran"))
        .collect()
}
