#[derive(Debug, Default)]
pub(crate) struct Saving {
    writing: bool,
    stale: bool,
}

impl Saving {
    pub(crate) fn begin(&mut self) -> bool {
        match self.writing {
            true => {
                self.stale = true;
                false
            }
            false => {
                self.writing = true;
                true
            }
        }
    }

    pub(crate) fn finish(&mut self) -> bool {
        self.writing = false;
        std::mem::take(&mut self.stale)
    }
}
