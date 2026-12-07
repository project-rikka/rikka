use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::ioctl::{IntegerSetter, Opcode, ioctl};

use crate::error::{Error, Result};
use crate::message::{Reading, VCP_REPLY_SIZE, Vcp, get_request, read_reply, set_request};

const I2C_SLAVE: Opcode = 0x0703;
const DDC_CI: u8 = 0x37;
const EDID: u8 = 0x50;
const EDID_BLOCK: usize = 128;

const REPLY_DELAY: Duration = Duration::from_millis(40);
const WRITE_DELAY: Duration = Duration::from_millis(50);
const RETRY_DELAY: Duration = Duration::from_millis(100);
const READ_ATTEMPTS: usize = 5;
const WRITE_ATTEMPTS: usize = 3;

#[derive(Debug)]
pub struct Bus {
    path: PathBuf,
    file: File,
}

impl Bus {
    pub fn open(path: impl Into<PathBuf>) -> Result<Bus> {
        let path = path.into();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|source| Error::Open {
                path: path.clone(),
                source,
            })?;
        Ok(Bus { path, file })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn edid(&mut self) -> Result<Vec<u8>> {
        self.address(EDID)?;
        self.file.write_all(&[0]).map_err(Error::transfer)?;
        let mut block = vec![0; EDID_BLOCK];
        self.file.read_exact(&mut block).map_err(Error::transfer)?;
        Ok(block)
    }

    pub fn read(&mut self, vcp: Vcp) -> Result<Reading> {
        attempt(READ_ATTEMPTS, || {
            self.address(DDC_CI)?;
            self.file
                .write_all(&get_request(vcp))
                .map_err(Error::transfer)?;
            std::thread::sleep(REPLY_DELAY);
            let mut reply = [0; VCP_REPLY_SIZE];
            self.file.read_exact(&mut reply).map_err(Error::transfer)?;
            read_reply(vcp, &reply)
        })
    }

    pub fn write(&mut self, vcp: Vcp, value: u16) -> Result<()> {
        attempt(WRITE_ATTEMPTS, || {
            self.address(DDC_CI)?;
            self.file
                .write_all(&set_request(vcp, value))
                .map_err(Error::transfer)?;
            std::thread::sleep(WRITE_DELAY);
            Ok(())
        })
    }

    fn address(&self, address: u8) -> Result<()> {
        let target = unsafe { IntegerSetter::<I2C_SLAVE>::new_usize(usize::from(address)) };
        unsafe { ioctl(&self.file, target) }.map_err(|error| Error::transfer(error.into()))
    }
}

fn attempt<T>(attempts: usize, mut run: impl FnMut() -> Result<T>) -> Result<T> {
    let mut left = attempts;
    loop {
        match run() {
            Err(error) if error.is_transient() && left > 1 => {
                left -= 1;
                std::thread::sleep(RETRY_DELAY);
            }
            done => return done,
        }
    }
}
