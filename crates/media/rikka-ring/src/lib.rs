use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[repr(align(128))]
struct Padded(AtomicUsize);

struct Inner<T> {
    head: Padded,
    tail: Padded,
    mask: usize,
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
}

unsafe impl<T: Send> Send for Inner<T> {}
unsafe impl<T: Send> Sync for Inner<T> {}

impl<T> Inner<T> {
    fn capacity(&self) -> usize {
        self.mask + 1
    }
}

impl<T> Drop for Inner<T> {
    fn drop(&mut self) {
        let head = *self.head.0.get_mut();
        let tail = *self.tail.0.get_mut();
        let mut index = head;
        while index != tail {
            unsafe { (*self.slots[index & self.mask].get()).assume_init_drop() };
            index = index.wrapping_add(1);
        }
    }
}

pub struct Producer<T> {
    inner: Arc<Inner<T>>,
    tail: usize,
    head: usize,
}

pub struct Consumer<T> {
    inner: Arc<Inner<T>>,
    head: usize,
    tail: usize,
}

pub fn channel<T>(min_capacity: usize) -> (Producer<T>, Consumer<T>) {
    let capacity = min_capacity.max(2).next_power_of_two();
    let slots = (0..capacity)
        .map(|_| UnsafeCell::new(MaybeUninit::uninit()))
        .collect();
    let inner = Arc::new(Inner {
        head: Padded(AtomicUsize::new(0)),
        tail: Padded(AtomicUsize::new(0)),
        mask: capacity - 1,
        slots,
    });
    (
        Producer {
            inner: inner.clone(),
            tail: 0,
            head: 0,
        },
        Consumer {
            inner,
            head: 0,
            tail: 0,
        },
    )
}

pub struct Reservation<'a, T> {
    producer: &'a mut Producer<T>,
}

impl<T> Reservation<'_, T> {
    pub fn put(self, value: T) {
        let producer = self.producer;
        let inner = &*producer.inner;
        unsafe { (*inner.slots[producer.tail & inner.mask].get()).write(value) };
        producer.publish(1);
    }
}

impl<T> Producer<T> {
    pub fn reserve(&mut self) -> Option<Reservation<'_, T>> {
        match self.room(1) {
            0 => None,
            _ => Some(Reservation { producer: self }),
        }
    }

    pub fn push(&mut self, value: T) -> Result<(), T> {
        match self.reserve() {
            Some(reservation) => {
                reservation.put(value);
                Ok(())
            }
            None => Err(value),
        }
    }

    pub fn len(&self) -> usize {
        self.tail
            .wrapping_sub(self.inner.head.0.load(Ordering::Acquire))
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn free(&self) -> usize {
        self.inner.capacity() - self.len()
    }

    pub fn position(&self) -> u64 {
        self.tail as u64
    }

    fn room(&mut self, wanted: usize) -> usize {
        let capacity = self.inner.capacity();
        let free = capacity - self.tail.wrapping_sub(self.head);
        if free >= wanted {
            return free;
        }
        self.head = self.inner.head.0.load(Ordering::Acquire);
        capacity - self.tail.wrapping_sub(self.head)
    }

    fn publish(&mut self, count: usize) {
        self.tail = self.tail.wrapping_add(count);
        self.inner.tail.0.store(self.tail, Ordering::Release);
    }
}

impl<T: Copy> Producer<T> {
    pub fn push_slice(&mut self, values: &[T]) -> usize {
        let count = values.len().min(self.room(values.len()));
        let inner = &*self.inner;
        let start = self.tail & inner.mask;
        let first = count.min(inner.capacity() - start);
        unsafe {
            std::ptr::copy_nonoverlapping(
                values.as_ptr(),
                inner.slots[start].get().cast::<T>(),
                first,
            );
            if first < count {
                std::ptr::copy_nonoverlapping(
                    values.as_ptr().add(first),
                    inner.slots[0].get().cast::<T>(),
                    count - first,
                );
            }
        }
        self.publish(count);
        count
    }
}

impl<T> Consumer<T> {
    pub fn pop(&mut self) -> Option<T> {
        if self.ready(1) == 0 {
            return None;
        }
        let inner = &*self.inner;
        let value = unsafe { (*inner.slots[self.head & inner.mask].get()).assume_init_read() };
        self.release(self.head.wrapping_add(1));
        Some(value)
    }

    pub fn len(&self) -> usize {
        self.inner
            .tail
            .0
            .load(Ordering::Acquire)
            .wrapping_sub(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn free(&self) -> usize {
        self.inner.capacity() - self.len()
    }

    pub fn position(&self) -> u64 {
        self.head as u64
    }

    fn ready(&mut self, wanted: usize) -> usize {
        let available = self.tail.wrapping_sub(self.head);
        if available >= wanted {
            return available;
        }
        self.tail = self.inner.tail.0.load(Ordering::Acquire);
        self.tail.wrapping_sub(self.head)
    }

    fn release(&mut self, head: usize) {
        self.head = head;
        self.inner.head.0.store(head, Ordering::Release);
    }
}

impl<T: Copy> Consumer<T> {
    pub fn pop_slice(&mut self, values: &mut [T]) -> usize {
        self.pop_slice_before(values, u64::MAX)
    }

    pub fn pop_slice_before(&mut self, values: &mut [T], end: u64) -> usize {
        let before_end =
            usize::try_from(end.saturating_sub(self.head as u64)).unwrap_or(usize::MAX);
        let wanted = values.len().min(before_end);
        let count = wanted.min(self.ready(wanted));
        let inner = &*self.inner;
        let start = self.head & inner.mask;
        let first = count.min(inner.capacity() - start);
        unsafe {
            std::ptr::copy_nonoverlapping(
                inner.slots[start].get().cast::<T>(),
                values.as_mut_ptr(),
                first,
            );
            if first < count {
                std::ptr::copy_nonoverlapping(
                    inner.slots[0].get().cast::<T>(),
                    values.as_mut_ptr().add(first),
                    count - first,
                );
            }
        }
        self.release(self.head.wrapping_add(count));
        count
    }

    pub fn clear(&mut self) {
        self.tail = self.inner.tail.0.load(Ordering::Acquire);
        self.release(self.tail);
    }

    pub fn skip_to(&mut self, position: u64) {
        let target = usize::try_from(position).unwrap_or(usize::MAX);
        if target <= self.head {
            return;
        }
        self.tail = self.inner.tail.0.load(Ordering::Acquire);
        self.release(target.min(self.tail));
    }
}

impl<T> std::fmt::Debug for Producer<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Producer")
            .field("len", &self.len())
            .field("free", &self.free())
            .finish()
    }
}

impl<T> std::fmt::Debug for Consumer<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Consumer")
            .field("len", &self.len())
            .field("free", &self.free())
            .finish()
    }
}

impl<T> std::fmt::Debug for Reservation<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reservation")
            .field("tail", &self.producer.tail)
            .finish()
    }
}
