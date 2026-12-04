use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;

use rikka_file_format::{BinaryFormat, Codec, DecodeError, Reader, Writer};

use crate::options::Options;

const FILE: &str = "options.bin";
const FORMAT: BinaryFormat = BinaryFormat::new("rikka-nixos-options", *b"RKNIXOPT");
const LEAST_PAIR_BYTES: usize = 8;

pub(crate) struct Evaluated<'a> {
    pub(crate) source: &'a str,
    pub(crate) system: &'a str,
}

impl Evaluated<'_> {
    pub(crate) fn load(&self, folder: &Path) -> Option<Options> {
        let path = folder.join(FILE);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return None,
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "failed to read the option cache");
                return None;
            }
        };
        self.decode(&bytes).unwrap_or_else(|error| {
            tracing::debug!(%error, path = %path.display(), "ignoring an unreadable option cache");
            None
        })
    }

    pub(crate) fn store(&self, folder: &Path, options: &Options) {
        let path = folder.join(FILE);
        if let Err(error) = rikka_fs::replace(&path, self.encode(options)) {
            tracing::warn!(%error, path = %path.display(), "failed to write the option cache");
        }
    }

    fn decode(&self, bytes: &[u8]) -> Result<Option<Options>, DecodeError> {
        let mut input = Reader::new(bytes);
        FORMAT.read_header(&mut input)?;
        if input.str()? != self.source || input.str()? != self.system {
            return Ok(None);
        }
        let options = Options {
            modules_by_package: map(&mut input)?,
            enables: map(&mut input)?,
            recipe_options: map(&mut input)?,
            installs: map(&mut input)?,
        };
        input.finish()?;
        Ok(Some(options))
    }

    fn encode(&self, options: &Options) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut out = Writer::new(&mut bytes);
        FORMAT.write_header(&mut out);
        out.str(self.source);
        out.str(self.system);
        put_map(&mut out, &options.modules_by_package);
        put_map(&mut out, &options.enables);
        put_map(&mut out, &options.recipe_options);
        put_map(&mut out, &options.installs);
        bytes
    }
}

fn put_map<V: Codec>(out: &mut Writer<'_>, map: &HashMap<String, V>) {
    let mut pairs: Vec<(&String, &V)> = map.iter().collect();
    pairs.sort_unstable_by_key(|(key, _)| *key);
    out.count64(pairs.len());
    for (key, value) in pairs {
        out.str(key);
        out.put(value);
    }
}

fn map<V: Codec<Error = DecodeError>>(
    input: &mut Reader<'_>,
) -> Result<HashMap<String, V>, DecodeError> {
    let count = input.count64(LEAST_PAIR_BYTES)?;
    (0..count)
        .map(|_| Ok((input.str()?.to_owned(), input.get::<V>()?)))
        .collect()
}
