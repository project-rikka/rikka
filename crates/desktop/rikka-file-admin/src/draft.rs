use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::os::fd::{AsFd, BorrowedFd};

use rikka_file_admin_protocol::{Refusal, TimeRecord};
use rikka_file_operations::{Attributes, Sink};
use zbus::Proxy;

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

    pub fn commit(self) -> io::Result<()> {
        let token = self.token;
        self.finish("Commit", &(token,))
    }

    fn finish<B>(mut self, method: &str, body: &B) -> io::Result<()>
    where
        B: serde::Serialize + zbus::DynamicType,
    {
        self.file.flush()?;
        zbus::block_on(self.session.call::<_, _, ()>(method, body))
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
    fn commit(self: Box<Self>, attributes: Attributes) -> io::Result<()> {
        let modified = TimeRecord::from(attributes.modified());
        let body = (self.token, attributes.mode(), modified);
        self.finish("CommitCopy", &body)
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        if let Err(error) = zbus::block_on(self.session.call_noreply("Abandon", &(self.token,))) {
            tracing::warn!(%error, "failed to abandon an administrator draft");
        }
    }
}
