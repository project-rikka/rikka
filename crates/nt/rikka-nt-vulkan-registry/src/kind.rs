#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Plain(u32, u32),
    Word,
    Objects(u32),
    Inline(usize),
    Choice(usize, usize),
    Next,
    Ignored,
    To(Target, Count, Access),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Target {
    Words,
    Objects,
    Structures(usize),
    Addresses(usize),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Count {
    One,
    Member(usize),
    Behind(usize),
    Through(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    Read,
    Write,
}

pub(crate) const INT: Kind = Kind::Plain(4, 4);
pub(crate) const LONG: Kind = Kind::Plain(8, 8);
pub(crate) const WORD: Kind = Kind::Word;

#[derive(Debug)]
pub(crate) struct Structure {
    pub(crate) name: &'static str,
    pub(crate) sort: Option<i32>,
    pub(crate) members: &'static [Kind],
}

#[derive(Debug)]
pub(crate) struct Choice {
    pub(crate) name: &'static str,
    pub(crate) kinds: &'static [(&'static [i32], Kind)],
}

/// A command of Vulkan.
#[derive(Debug)]
pub struct Command {
    pub name: &'static str,
    /// Whether it asks a graphics processor that no device was made of yet.
    pub is_of_physical_device: bool,
    /// Bits for the parameters that are floating point numbers.
    pub floats: u32,
    pub(crate) parameters: &'static [Kind],
}

impl Command {
    /// Where the callbacks for memory of the caller are among the parameters.
    #[must_use]
    pub fn allocator(&self) -> Option<usize> {
        self.parameters
            .iter()
            .position(|kind| matches!(kind, Kind::Ignored))
    }

    /// How many parameters it has.
    #[must_use]
    pub const fn count(&self) -> u8 {
        self.parameters.len() as u8
    }

    /// Bits for the parameters that take 64 bits even from programs of 32.
    #[must_use]
    pub const fn longs(&self) -> u32 {
        let mut longs = 0;
        let mut index = 0;
        while index < self.parameters.len() {
            if let Kind::Plain(8, _) = self.parameters[index] {
                longs |= 1 << index;
            }
            index += 1;
        }
        longs
    }

    /// Bits for the parameters the driver learns nothing of.
    #[must_use]
    pub const fn ignored(&self) -> u32 {
        let mut ignored = 0;
        let mut index = 0;
        while index < self.parameters.len() {
            if let Kind::Ignored = self.parameters[index] {
                ignored |= 1 << index;
            }
            index += 1;
        }
        ignored
    }
}
