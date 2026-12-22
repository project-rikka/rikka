mod dff;
mod dsf;
mod info;
mod layout;
mod reader;

use std::io::{Read, Seek, SeekFrom};

pub use info::DsdInfo;
pub use reader::DsdReader;

use layout::Header;

fn header(source: &mut (impl Read + Seek)) -> Option<Header> {
    let found = dsf::header(source).or_else(|| dff::header(source))?;
    let file_bytes = source.seek(SeekFrom::End(0)).ok()?;
    Some(found.held_in(file_bytes))
}
