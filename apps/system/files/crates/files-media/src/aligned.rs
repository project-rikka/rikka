pub(crate) const ALIGNMENT: usize = 4096;

pub(crate) struct Aligned {
    storage: Vec<u8>,
    offset: usize,
    len: usize,
}

impl Aligned {
    pub(crate) fn new(len: usize) -> Aligned {
        let storage = vec![0; len + ALIGNMENT];
        let offset = storage.as_ptr().align_offset(ALIGNMENT);
        Aligned {
            storage,
            offset,
            len,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn as_slice(&self) -> &[u8] {
        &self.storage[self.offset..self.offset + self.len]
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.storage[self.offset..self.offset + self.len]
    }
}

pub(crate) fn round_up(length: usize, unit: usize) -> usize {
    length.div_ceil(unit) * unit
}
