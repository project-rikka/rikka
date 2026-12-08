use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::os::fd::{AsFd, BorrowedFd};

use rikka_file_admin_protocol::Refusal;
use rikka_file_operations::Sink;
use zbus::blocking::Proxy;

#[derive(Debug)]
pub struct Draft {
    file: BufWriter<File>,
    token: u64,
    session: Proxy<'static>,
    committed: bool,
}

impl Draft {
    pub(crate) fn new(file: File, token: u64, session: Proxy<'static>) -> Self {
        Self {
            file: BufWriter::new(file),
            token,
            session,
            committed: false,
        }
    }

    pub fn commit(mut self) -> io::Result<()> {
        self.file.flush()?;
        self.session
            .call::<_, _, ()>("Commit", &(self.token,))
            .map_err(|error| io::Error::from(Refusal::from(error)))?;
        self.committed = true;
        Ok(())
    }
}

impl Write for Draft {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl AsFd for Draft {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.file.get_ref().as_fd()
    }
}

impl Sink for Draft {
    fn commit(self: Box<Self>) -> io::Result<()> {
        Draft::commit(*self)
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        if let Err(error) = self.session.call_noreply("Abandon", &(self.token,)) {
            tracing::warn!(%error, "failed to abandon an administrator draft");
        }
    }
}
