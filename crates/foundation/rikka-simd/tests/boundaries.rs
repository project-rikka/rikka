use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind};

use rikka_simd::prelude::*;

use crate::support::{Sample, assert_lanes, each_level, lanes};

trait Position: Element + Debug {
    fn at(index: usize) -> Self;
    fn far() -> Vec<Self>;
}

impl Position for u32 {
    fn at(index: usize) -> Self {
        index as u32
    }

    fn far() -> Vec<Self> {
        vec![i32::MAX as u32, 1 << 31, u32::MAX]
    }
}

impl Position for u64 {
    fn at(index: usize) -> Self {
        index as u64
    }

    fn far() -> Vec<Self> {
        vec![1 << 31, u64::from(u32::MAX) + 1, 1 << 63, u64::MAX]
    }
}

fn panics(action: impl FnOnce()) -> bool {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let panicked = catch_unwind(AssertUnwindSafe(action)).is_err();
    std::panic::set_hook(report);
    panicked
}

fn boundaries<V: Gather>(name: &str)
where
    V::Elem: Sample,
    <V::Index as Vector>::Elem: Position,
{
    let samples = V::Elem::samples();
    let full: V = V::load(&samples[5..5 + V::LANES]);
    for len in 0..=2 * V::LANES + 1 {
        let context = |op: &str| format!("{name} {op} of {len}");
        let slice = &samples[..len];

        let mut padded = slice.to_vec();
        padded.resize(V::LANES.max(len), V::Elem::default());
        padded.truncate(V::LANES);
        assert_lanes(
            &context("load_partial"),
            &lanes(V::load_partial(slice)),
            &padded,
        );

        let mut target = samples[40..40 + len].to_vec();
        let mut expected = target.clone();
        let copied = len.min(V::LANES);
        expected[..copied].copy_from_slice(&lanes(full)[..copied]);
        full.store_partial(&mut target);
        assert_lanes(&context("store_partial"), &target, &expected);

        match len < V::LANES {
            true => {
                assert!(
                    panics(|| {
                        let _ = V::load(slice);
                    }),
                    "{}",
                    context("short load")
                );
                let mut short = slice.to_vec();
                assert!(
                    panics(|| full.store(&mut short)),
                    "{}",
                    context("short store")
                );
            }
            false => assert_lanes(&context("load"), &lanes(V::load(slice)), &slice[..V::LANES]),
        }

        if len == 0 {
            continue;
        }
        let valid: Vec<usize> = (0..V::LANES)
            .map(|lane| (lane * 7 + len - 1) % len)
            .collect();
        let indices: Vec<_> = valid.iter().map(|&index| Position::at(index)).collect();
        let gathered: Vec<_> = valid.iter().map(|&index| slice[index]).collect();
        assert_lanes(
            &context("gather"),
            &lanes(V::gather(slice, V::Index::load(&indices))),
            &gathered,
        );
        let mut outside = <V::Index as Vector>::Elem::far();
        outside.push(Position::at(len));
        for lane in 0..V::LANES {
            for &bad in &outside {
                let mut indices = indices.clone();
                indices[lane] = bad;
                let index = V::Index::load(&indices);
                assert!(
                    panics(|| {
                        let _ = V::gather(slice, index);
                    }),
                    "{} accepted {bad:?} in lane {lane}",
                    context("gather")
                );
            }
        }
    }
}

#[inline(always)]
fn every_vector<S: Simd>(_: S) {
    boundaries::<S::I32x1>("I32x1");
    boundaries::<S::I32x4>("I32x4");
    boundaries::<S::U32x8>("U32x8");
    boundaries::<S::I32x16>("I32x16");
    boundaries::<S::U32s>("U32s");
    boundaries::<S::U64x2>("U64x2");
    boundaries::<S::I64x4>("I64x4");
    boundaries::<S::U64x8>("U64x8");
    boundaries::<S::I64s>("I64s");
    boundaries::<S::F32x4>("F32x4");
    boundaries::<S::F32x16>("F32x16");
    boundaries::<S::F64x2>("F64x2");
    boundaries::<S::F64x8>("F64x8");
}

#[test]
fn partial_access_and_gather_agree_with_scalar_at_every_length_and_bad_lane() {
    each_level!(every_vector);
}
