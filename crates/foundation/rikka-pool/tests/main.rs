use std::cell::Cell;

use rikka_pool::IdlePool;

#[test]
fn a_resource_is_reused_until_the_pool_is_full() {
    let opened = Cell::new(0);
    let open = || -> Result<u32, ()> {
        opened.set(opened.get() + 1);
        Ok(opened.get())
    };
    let pool = IdlePool::new(1);
    assert_eq!(pool.with(open, |resource| *resource), Ok(1));
    assert_eq!(pool.with(open, |resource| *resource), Ok(1));
    assert_eq!(opened.get(), 1);
    pool.clear();
    assert_eq!(pool.with(open, |resource| *resource), Ok(2));
}

#[test]
fn resources_beyond_the_idle_limit_are_dropped() {
    let pool: IdlePool<u32> = IdlePool::new(1);
    let opened = Cell::new(0);
    let open = || -> Result<u32, ()> {
        opened.set(opened.get() + 1);
        Ok(opened.get())
    };
    let nested = pool.with(open, |first| pool.with(open, |second| (*first, *second)));
    assert_eq!(nested, Ok(Ok((1, 2))));
    let kept = pool.with(open, |resource| *resource);
    assert_eq!(kept, Ok(2));
}

#[test]
fn a_failed_open_is_reported() {
    let pool: IdlePool<u32> = IdlePool::new(1);
    assert_eq!(
        pool.with(|| Err("closed"), |resource| *resource),
        Err("closed")
    );
}
