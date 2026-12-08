use std::fs::File;
use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::Error;
use crate::image::Image;

pub(crate) struct Source {
    reader: Box<dyn Read>,
    consumed: Arc<AtomicU64>,
    total: u64,
}

impl Source {
    pub(crate) fn open(image: &Image) -> Result<Source, Error> {
        let file = File::open(&image.path).map_err(|error| Error::Read(error.to_string()))?;
        let consumed = Arc::new(AtomicU64::new(0));
        let counted = Counted {
            inner: file,
            consumed: Arc::clone(&consumed),
        };
        let reader: Box<dyn Read> = match image.compression {
            Some(compression) => compression
                .decoder(counted)
                .map_err(|error| Error::Read(error.to_string()))?,
            None => Box::new(counted),
        };
        Ok(Source {
            reader,
            consumed,
            total: image.size,
        })
    }

    pub(crate) fn total(&self) -> u64 {
        self.total
    }

    pub(crate) fn consumed(&self) -> u64 {
        self.consumed.load(Ordering::Relaxed)
    }

    pub(crate) fn fill(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        let mut filled = 0;
        while filled < buffer.len() {
            match self.reader.read(&mut buffer[filled..]) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(Error::Read(error.to_string())),
            }
        }
        Ok(filled)
    }
}

struct Counted<R> {
    inner: R,
    consumed: Arc<AtomicU64>,
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buffer)?;
        self.consumed.fetch_add(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}
