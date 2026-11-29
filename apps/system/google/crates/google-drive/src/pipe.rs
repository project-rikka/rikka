use std::io::Write;
use std::path::Path;
use std::pin::Pin;

use futures_util::{Stream, StreamExt, stream};
use google_locker::{Opener, PREFIX, Sealer};
use rikka_net::{Bytes, Progress, Response};
use tokio::io::AsyncReadExt;

use crate::error::{Error, Result};

const READ: usize = 256 * 1024;
const WRITING_AHEAD: usize = 8;

enum Written {
    Piece(Bytes),
    Done,
}

pub(crate) type Pieces = Pin<Box<dyn Stream<Item = Result<Bytes>> + Send>>;

pub(crate) fn metered(response: Response, progress: impl Fn(Progress) + Send + 'static) -> Pieces {
    let total = response.content_length();
    let mut moved = 0_u64;
    Box::pin(response.bytes_stream().map(move |piece| {
        let piece = piece?;
        moved += piece.len() as u64;
        progress(Progress {
            transferred: moved,
            total,
            ..Progress::default()
        });
        Ok(piece)
    }))
}

pub(crate) fn reading(file: tokio::fs::File, path: &Path) -> Pieces {
    let path = path.to_owned();
    Box::pin(stream::try_unfold(file, move |mut file| {
        let path = path.clone();
        async move {
            let mut buffer = vec![0; READ];
            let read = file
                .read(&mut buffer)
                .await
                .map_err(|source| Error::File { path, source })?;
            if read == 0 {
                return Ok(None);
            }
            buffer.truncate(read);
            Ok(Some((Bytes::from(buffer), file)))
        }
    }))
}

pub(crate) async fn split_header(pieces: &mut Pieces) -> Result<(Vec<u8>, Bytes)> {
    let mut buffer = Vec::new();
    loop {
        if buffer.len() >= PREFIX {
            let length = google_locker::header_length(&buffer)?;
            if buffer.len() >= length {
                let rest = buffer.split_off(length);
                return Ok((buffer, Bytes::from(rest)));
            }
        }
        match pieces.next().await.transpose()? {
            Some(piece) => buffer.extend_from_slice(&piece),
            None => return Err(google_locker::Error::Truncated.into()),
        }
    }
}

pub(crate) fn opened(leftover: Bytes, rest: Pieces, opener: Opener) -> Pieces {
    let pieces: Pieces = Box::pin(stream::once(async move { Ok(leftover) }).chain(rest));
    Box::pin(stream::try_unfold(
        Some((pieces, opener)),
        |state| async move {
            let Some((mut pieces, mut opener)) = state else {
                return Ok(None);
            };
            loop {
                match pieces.next().await.transpose()? {
                    Some(piece) => {
                        let mut plain = Vec::new();
                        opener.open(&piece, &mut plain)?;
                        if !plain.is_empty() {
                            return Ok(Some((Bytes::from(plain), Some((pieces, opener)))));
                        }
                    }
                    None => {
                        opener.finish()?;
                        return Ok(None);
                    }
                }
            }
        },
    ))
}

pub(crate) fn sealed(plain: Pieces, sealer: Sealer) -> Pieces {
    let header = Bytes::copy_from_slice(sealer.header());
    let body = stream::try_unfold(Some((plain, sealer)), |state| async move {
        let Some((mut plain, mut sealer)) = state else {
            return Ok(None);
        };
        loop {
            let mut sealed = Vec::new();
            match plain.next().await.transpose()? {
                Some(piece) => {
                    sealer.seal(&piece, &mut sealed)?;
                    if !sealed.is_empty() {
                        return Ok(Some((Bytes::from(sealed), Some((plain, sealer)))));
                    }
                }
                None => {
                    sealer.finish(&mut sealed)?;
                    return Ok(Some((Bytes::from(sealed), None)));
                }
            }
        }
    });
    Box::pin(stream::once(async move { Ok(header) }).chain(body))
}

pub(crate) async fn prefix(mut response: Response, length: usize) -> Result<Vec<u8>> {
    let mut prefix = Vec::with_capacity(length);
    while prefix.len() < length {
        match response.chunk().await? {
            Some(piece) => prefix.extend_from_slice(&piece),
            None => return Err(google_locker::Error::Truncated.into()),
        }
    }
    prefix.truncate(length);
    Ok(prefix)
}

pub(crate) async fn write_to(mut pieces: Pieces, destination: &Path) -> Result<()> {
    let (sender, receiver) = tokio::sync::mpsc::channel(WRITING_AHEAD);
    let path = destination.to_owned();
    let writer = tokio::task::spawn_blocking(move || write_staged(&path, receiver));
    let streamed = async {
        while let Some(piece) = pieces.next().await.transpose()? {
            if sender.send(Written::Piece(piece)).await.is_err() {
                return Ok(());
            }
        }
        let _ = sender.send(Written::Done).await;
        Ok(())
    }
    .await;
    drop(sender);
    let written = writer.await.map_err(|error| Error::Write {
        path: destination.to_owned(),
        source: std::io::Error::other(error),
    })?;
    streamed.and(written)
}

fn write_staged(path: &Path, mut receiver: tokio::sync::mpsc::Receiver<Written>) -> Result<()> {
    let failed = |source| Error::Write {
        path: path.to_owned(),
        source,
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let mut staged = rikka_fs::Replace::new(path).stage().map_err(failed)?;
    while let Some(written) = receiver.blocking_recv() {
        match written {
            Written::Piece(piece) => staged.write_all(&piece).map_err(failed)?,
            Written::Done => return staged.commit().map_err(failed),
        }
    }
    Ok(())
}
