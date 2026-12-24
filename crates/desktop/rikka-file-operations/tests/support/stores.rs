use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use rikka_file_operations::{Attributes, Entry, Error, Landed, Local, Result, Sink, Store};

pub(crate) struct Gate {
    reading: Sender<()>,
    resume: Mutex<Option<Receiver<()>>>,
}

pub(crate) struct Gated {
    pub(crate) reading: Receiver<()>,
    pub(crate) resume: Sender<()>,
}

impl Gate {
    pub(crate) fn new() -> (Self, Gated) {
        let (reading, reading_seen) = channel();
        let (resume, resumed) = channel();
        let gate = Self {
            reading,
            resume: Mutex::new(Some(resumed)),
        };
        let gated = Gated {
            reading: reading_seen,
            resume,
        };
        (gate, gated)
    }
}

struct Paused {
    source: Box<dyn Read + Send>,
    reads: u32,
    reading: Sender<()>,
    resume: Option<Receiver<()>>,
}

impl Read for Paused {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.reads += 1;
        if self.reads == 2
            && let Some(resume) = self.resume.take()
        {
            self.reading.send(()).expect("the test listens");
            resume.recv().expect("the test resumes");
        }
        self.source.read(buffer)
    }
}

macro_rules! through_local {
    ($store:ty, |$this:ident, $at:ident| $read:expr, |$from:ident, $to:ident| $renames:expr) => {
        impl Store for $store {
            type Location = PathBuf;
            type Item = Entry;

            fn stat(&self, at: &PathBuf) -> Result<Entry, PathBuf> {
                Local.stat(at)
            }

            fn walk(&self, at: &PathBuf) -> Result<Vec<Entry>, PathBuf> {
                Local.walk(at)
            }

            fn create_directory(&self, at: &PathBuf) -> Result<(), PathBuf> {
                Local.create_directory(at)
            }

            fn delete(&self, at: &PathBuf) -> Result<(), PathBuf> {
                Local.delete(at)
            }

            fn trash(&self, at: &PathBuf) -> Result<PathBuf, PathBuf> {
                Local.trash(at)
            }

            fn restore(&self, at: &PathBuf) -> Result<PathBuf, PathBuf> {
                Local.restore(at)
            }

            fn read(&self, $at: &PathBuf) -> Result<Box<dyn Read + Send>, PathBuf> {
                let $this = self;
                $read
            }

            fn write(&self, at: &PathBuf) -> Result<Box<dyn Sink>, PathBuf> {
                Local.write(at)
            }

            fn link(&self, target: &Path, at: &PathBuf) -> Result<(), PathBuf> {
                Local.link(target, at)
            }

            fn set_attributes(&self, at: &PathBuf, attributes: Attributes) -> Result<(), PathBuf> {
                Local.set_attributes(at, attributes)
            }

            fn can_rename_across(&self, $from: &PathBuf, $to: &PathBuf) -> bool {
                $renames
            }

            fn rename_across(&self, from: &PathBuf, to: &PathBuf) -> Result<(), PathBuf> {
                Local.rename_across(from, to)
            }
        }
    };
}

through_local!(
    Gate,
    |gate, at| {
        let source = Local.read(at)?;
        let resume = gate.resume.lock().expect("the gate").take();
        Ok(Box::new(Paused {
            source,
            reads: 0,
            reading: gate.reading.clone(),
            resume,
        }))
    },
    |from, to| Local.can_rename_across(from, to)
);

pub(crate) struct Guarded {
    protected: PathBuf,
    grants: bool,
    elevated: AtomicBool,
}

impl Guarded {
    pub(crate) fn new(protected: PathBuf, grants: bool) -> Self {
        Self {
            protected,
            grants,
            elevated: AtomicBool::new(false),
        }
    }

    fn check(&self, at: &Path) -> Result<(), PathBuf> {
        if at.starts_with(&self.protected) && !self.elevated.load(Ordering::Relaxed) {
            return Err(Error::Denied {
                at: at.to_path_buf(),
            });
        }
        Ok(())
    }
}

impl Store for Guarded {
    type Location = PathBuf;
    type Item = Entry;

    fn stat(&self, at: &PathBuf) -> Result<Entry, PathBuf> {
        Local.stat(at)
    }

    fn walk(&self, at: &PathBuf) -> Result<Vec<Entry>, PathBuf> {
        Local.walk(at)
    }

    fn create_directory(&self, at: &PathBuf) -> Result<(), PathBuf> {
        self.check(at)?;
        Local.create_directory(at)
    }

    fn delete(&self, at: &PathBuf) -> Result<(), PathBuf> {
        self.check(at)?;
        Local.delete(at)
    }

    fn trash(&self, at: &PathBuf) -> Result<PathBuf, PathBuf> {
        if at.starts_with(&self.protected) {
            return Err(Error::Denied { at: at.clone() });
        }
        Local.trash(at)
    }

    fn restore(&self, at: &PathBuf) -> Result<PathBuf, PathBuf> {
        Local.restore(at)
    }

    fn read(&self, at: &PathBuf) -> Result<Box<dyn Read + Send>, PathBuf> {
        self.check(at)?;
        Local.read(at)
    }

    fn write(&self, at: &PathBuf) -> Result<Box<dyn Sink>, PathBuf> {
        self.check(at)?;
        Local.write(at)
    }

    fn copy_contents(
        &self,
        from: &PathBuf,
        to: &PathBuf,
        landed: &mut Landed<'_>,
    ) -> Option<Result<Box<dyn Sink>, PathBuf>> {
        if let Err(error) = self.check(from).and_then(|()| self.check(to)) {
            return Some(Err(error));
        }
        Local.copy_contents(from, to, landed)
    }

    fn link(&self, target: &Path, at: &PathBuf) -> Result<(), PathBuf> {
        self.check(at)?;
        Local.link(target, at)
    }

    fn set_attributes(&self, at: &PathBuf, attributes: Attributes) -> Result<(), PathBuf> {
        self.check(at)?;
        Local.set_attributes(at, attributes)
    }

    fn can_rename_across(&self, from: &PathBuf, to: &PathBuf) -> bool {
        Local.can_rename_across(from, to)
    }

    fn rename_across(&self, from: &PathBuf, to: &PathBuf) -> Result<(), PathBuf> {
        self.check(from)?;
        self.check(to)?;
        Local.rename_across(from, to)
    }

    fn can_elevate(&self) -> bool {
        !self.elevated.load(Ordering::Relaxed)
    }

    fn elevate(&self, at: &PathBuf) -> Result<(), PathBuf> {
        if !self.grants {
            return Err(Error::Denied { at: at.clone() });
        }
        self.elevated.store(true, Ordering::Relaxed);
        Ok(())
    }
}
