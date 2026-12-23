use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, OnceLock};

use bytemuck::Pod;
use glam::{Vec2, Vec3, Vec4};

use crate::digest::Digest;

#[cfg(target_endian = "big")]
compile_error!("arrays are kept in little-endian order");

/// A value an [`Array`] can hold, written as its little-endian bytes.
pub trait Element: Pod + PartialEq + fmt::Debug + Send + Sync + sealed::Sealed {
    #[doc(hidden)]
    const HAS_FLOATS: bool;
}

mod sealed {
    pub trait Sealed {}
}

macro_rules! elements {
    ($($kind:ty => $floats:literal),* $(,)?) => {$(
        impl sealed::Sealed for $kind {}

        impl Element for $kind {
            const HAS_FLOATS: bool = $floats;
        }
    )*};
}

elements! {
    u8 => false,
    u16 => false,
    u32 => false,
    i32 => false,
    [u32; 2] => false,
    [u32; 3] => false,
    f32 => true,
    Vec2 => true,
    Vec3 => true,
    Vec4 => true,
}

struct Data<T> {
    values: Vec<T>,
    digest: OnceLock<Digest>,
}

/// Numbers of a mesh. Copies share their memory until one of them is edited, and the hash is
/// computed once. An empty array is not stored.
pub struct Array<T>(Arc<Data<T>>);

impl<T: Element> Array<T> {
    #[must_use]
    pub fn new() -> Array<T> {
        Array::from(Vec::new())
    }

    /// Edits the values. Negative zeros become zeros once the edit ends.
    pub fn edit(&mut self) -> ArrayEdit<'_, T> {
        if Arc::get_mut(&mut self.0).is_none() {
            self.0 = Arc::new(Data {
                values: self.0.values.clone(),
                digest: OnceLock::new(),
            });
        }
        let data = Arc::get_mut(&mut self.0).expect("array was made unique");
        data.digest = OnceLock::new();
        ArrayEdit(&mut data.values)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.0.values)
    }

    pub(crate) fn from_bytes(bytes: &[u8], digest: Digest) -> Option<Array<T>> {
        if !bytes.len().is_multiple_of(size_of::<T>()) {
            return None;
        }
        let mut values = vec![T::zeroed(); bytes.len() / size_of::<T>()];
        bytemuck::cast_slice_mut::<T, u8>(&mut values).copy_from_slice(bytes);
        Some(Array(Arc::new(Data {
            values,
            digest: OnceLock::from(digest),
        })))
    }

    #[must_use]
    pub fn digest(&self) -> Digest {
        *self
            .0
            .digest
            .get_or_init(|| Digest::from_bytes(self.as_bytes()))
    }

    pub(crate) fn floats(&self) -> &[f32] {
        match T::HAS_FLOATS {
            true => bytemuck::cast_slice(&self.0.values),
            false => &[],
        }
    }

    #[must_use]
    pub fn shares_memory(&self, other: &Array<T>) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn settle<T: Element>(values: &mut [T]) {
    if T::HAS_FLOATS {
        for value in bytemuck::cast_slice_mut::<T, f32>(values) {
            if *value == 0.0 {
                *value = 0.0;
            }
        }
    }
}

/// Mutable access to the values of an [`Array`].
pub struct ArrayEdit<'a, T: Element>(&'a mut Vec<T>);

impl<T: Element> Deref for ArrayEdit<'_, T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Vec<T> {
        self.0
    }
}

impl<T: Element> DerefMut for ArrayEdit<'_, T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        self.0
    }
}

impl<T: Element> Drop for ArrayEdit<'_, T> {
    fn drop(&mut self) {
        settle(self.0);
    }
}

impl<T: Element> fmt::Debug for ArrayEdit<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: Element> From<Vec<T>> for Array<T> {
    fn from(mut values: Vec<T>) -> Array<T> {
        settle(&mut values);
        Array(Arc::new(Data {
            values,
            digest: OnceLock::new(),
        }))
    }
}

impl<T: Element> FromIterator<T> for Array<T> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Array<T> {
        Array::from(values.into_iter().collect::<Vec<T>>())
    }
}

impl<T: Element> Default for Array<T> {
    fn default() -> Array<T> {
        Array::new()
    }
}

impl<T> Clone for Array<T> {
    fn clone(&self) -> Array<T> {
        Array(Arc::clone(&self.0))
    }
}

impl<T> Deref for Array<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.0.values
    }
}

impl<T: Element> PartialEq for Array<T> {
    fn eq(&self, other: &Array<T>) -> bool {
        self.shares_memory(other)
            || match (self.0.digest.get(), other.0.digest.get()) {
                (Some(digest), Some(other)) => digest == other,
                _ => self.as_bytes() == other.as_bytes(),
            }
    }
}

impl<T: fmt::Debug> fmt::Debug for Array<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.len() {
            0..=8 => f.debug_list().entries(self.iter()).finish(),
            count => write!(f, "[{count} values]"),
        }
    }
}
