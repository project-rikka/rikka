use std::path::Path;

use rikka_model_core::{
    Confidence, Container, ContainerInfo, Error, ImportCtx, Member, Members, Model, Registry,
    Result, Stage,
};
use rikka_rk3d::{EXTENSION, Key, MEDIA_TYPE, Reader};
use rikka_types::CancelToken;

use crate::export::{IMPORTER, Purpose, to_model};

/// The member that shows the body as it is without any outfit.
pub const BODY: &str = "body";

const INFO: ContainerInfo = ContainerInfo {
    name: IMPORTER,
    extensions: &[EXTENSION],
};
const LOCAL_HEADER: usize = 30;
const MEDIA_TYPE_NAME: &[u8] = b"mimetype";

/// Opens `.rk3d` files as models, one for every outfit and one for the bare body.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rk3dFiles;

/// The outfit a member of a file means.
#[must_use]
pub fn outfit_of(member: &str) -> Option<Key> {
    Key::new(member).ok().filter(|key| key.as_str() != BODY)
}

fn refused(error: rikka_rk3d::Error) -> Error {
    match error {
        rikka_rk3d::Error::Read { source, .. } => Error::Io(source),
        error => Error::Damaged(error.to_string()),
    }
}

impl Container for Rk3dFiles {
    fn info(&self) -> ContainerInfo {
        INFO
    }

    fn sniff(&self, head: &[u8]) -> Confidence {
        let is_ours = head
            .get(LOCAL_HEADER..)
            .and_then(|rest| rest.strip_prefix(MEDIA_TYPE_NAME))
            .is_some_and(|rest| rest.starts_with(MEDIA_TYPE.as_bytes()));
        match is_ours {
            true => Confidence::Yes,
            false => Confidence::No,
        }
    }

    fn members(&self, path: &Path, cancel: &CancelToken) -> Result<Members> {
        let reader = Reader::open(path).map_err(refused)?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let preferred = reader
            .info()
            .default_outfit
            .as_ref()
            .map_or(BODY, Key::as_str)
            .to_owned();
        let name = &reader.info().name;
        let outfits = reader.outfits().map(|(key, label)| {
            Member::new(key.as_str()).labelled(match label.is_empty() {
                true => key.as_str(),
                false => label,
            })
        });
        let body = Member::new(BODY).labelled(match name.is_empty() {
            true => BODY,
            false => name,
        });
        Ok(Members::new(outfits.chain([body])).preferring(&preferred))
    }

    fn read(
        &self,
        path: &Path,
        member: &str,
        _: &Registry,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<Model> {
        ctx.report(Stage::Parsing, 0.0);
        let outfit = outfit_of(member);
        let reader = Reader::open(path).map_err(refused)?;
        ctx.checkpoint()?;
        let partial = reader.read_outfit(outfit.as_ref()).map_err(refused)?;
        ctx.report(Stage::Parsing, 0.5);
        ctx.checkpoint()?;
        let model = to_model(partial.document(), outfit.as_ref(), Purpose::View)?;
        ctx.report(Stage::Parsing, 1.0);
        Ok(model)
    }
}
