use std::io::{Read, Write};
use std::ops::ControlFlow;
use std::path::Path;

use crate::address::Address;
use crate::attributes::Attributes;
use crate::error::{Action, Error, Result};
use crate::item::Item;

pub trait Sink: Write + Send {
    /// Puts the file under its name, already carrying `attributes` as far as its place can.
    fn commit(self: Box<Self>, attributes: Attributes) -> std::io::Result<()>;
}

pub type ReadSink<'a, L> = dyn FnMut(usize, Result<&mut dyn Read, L>) -> Result<(), L> + 'a;

pub type Landed<'a> = dyn FnMut(u64) -> ControlFlow<()> + 'a;

pub trait Store: Send + Sync + 'static {
    type Location: Address;
    type Item: Item<Location = Self::Location>;

    fn stat(&self, at: &Self::Location) -> Result<Self::Item, Self::Location>;

    fn walk(&self, at: &Self::Location) -> Result<Vec<Self::Item>, Self::Location>;

    fn create_directory(&self, at: &Self::Location) -> Result<(), Self::Location>;

    fn delete(&self, at: &Self::Location) -> Result<(), Self::Location>;

    fn trash(&self, at: &Self::Location) -> Result<Self::Location, Self::Location>;

    fn restore(&self, at: &Self::Location) -> Result<Self::Location, Self::Location>;

    fn read(&self, at: &Self::Location) -> Result<Box<dyn Read + Send>, Self::Location>;

    fn read_each(
        &self,
        at: &[Self::Location],
        take: &mut ReadSink<'_, Self::Location>,
    ) -> Result<(), Self::Location> {
        for (position, location) in at.iter().enumerate() {
            match self.read(location) {
                Ok(mut source) => take(position, Ok(&mut source))?,
                Err(error) => take(position, Err(error))?,
            }
        }
        Ok(())
    }

    fn write(&self, at: &Self::Location) -> Result<Box<dyn Sink>, Self::Location>;

    fn copy_contents(
        &self,
        _from: &Self::Location,
        _to: &Self::Location,
        _landed: &mut Landed<'_>,
    ) -> Option<Result<Box<dyn Sink>, Self::Location>> {
        None
    }

    fn link(&self, _target: &Path, at: &Self::Location) -> Result<(), Self::Location> {
        Err(Error::Unsupported {
            at: at.clone(),
            action: Action::Create,
        })
    }

    /// Gives the folder at `at` the `attributes` of the one it was copied from.
    fn set_attributes(
        &self,
        at: &Self::Location,
        attributes: Attributes,
    ) -> Result<(), Self::Location>;

    fn can_rename_across(&self, from: &Self::Location, to: &Self::Location) -> bool;

    fn rename_across(
        &self,
        from: &Self::Location,
        to: &Self::Location,
    ) -> Result<(), Self::Location>;

    fn can_elevate(&self) -> bool {
        false
    }

    fn elevate(&self, at: &Self::Location) -> Result<(), Self::Location> {
        Err(Error::Denied { at: at.clone() })
    }
}
