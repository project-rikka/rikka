use std::borrow::Cow;

use rikka_format::unique_name;
use rikka_model_core::path::{file_name, has_extension};
use rikka_model_core::{ExportCtx, Image, Result, Warning, mime};
use rustc_hash::FxHashMap;

use crate::PARALLEL;

pub(crate) struct Portable<'a> {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Cow<'a, [u8]>,
}

pub(crate) fn portable<'a>(
    images: &'a [Image],
    ctx: &mut ExportCtx<'_>,
) -> Result<Vec<Portable<'a>>> {
    ctx.checkpoint()?;
    let converted = PARALLEL.map(images, |image| match mime::sniff(&image.bytes) {
        Some("image/png" | "image/jpeg") => None,
        _ => Some(as_png(&image.bytes)),
    });
    ctx.checkpoint()?;

    let mut renamed = Vec::with_capacity(images.len());
    let mut written = Vec::with_capacity(images.len());
    for ((index, image), converted) in images.iter().enumerate().zip(converted) {
        let name = image.file_name(index).into_owned();
        let (bytes, is_renamed) = match converted {
            Some(Ok(png)) => (Cow::Owned(png), !has_extension(&name, &["png"])),
            kept => {
                if let Some(Err(error)) = kept {
                    ctx.warn(Warning::Unsupported(format!(
                        "image \"{name}\" is kept in a format glTF does not allow: {error}"
                    )));
                }
                (Cow::Borrowed(&image.bytes[..]), false)
            }
        };
        renamed.push(is_renamed);
        written.push(Portable {
            mime: mime::guess(&bytes, &name),
            name: match is_renamed {
                true => png_name(&name),
                false => name,
            },
            bytes,
        });
    }
    separate(&mut written, &renamed);
    Ok(written)
}

fn as_png(bytes: &[u8]) -> rikka_image::Result<Vec<u8>> {
    rikka_image::read(bytes)
        .as_texture()
        .decode()?
        .encode(rikka_image::Png)
}

fn png_name(name: &str) -> String {
    let folder = &name[..name.len() - file_name(name).len()];
    let stem = rikka_format::name_stem(file_name(name));
    format!("{folder}{stem}.png")
}

fn separate(images: &mut [Portable<'_>], renamed: &[bool]) {
    let place = |name: &str| name.replace('\\', "/").to_lowercase();
    let mut holders: FxHashMap<String, usize> = FxHashMap::default();
    let mut order: Vec<usize> = (0..images.len()).collect();
    order.sort_by_key(|&index| renamed[index]);
    for index in order {
        let name = unique_name(&images[index].name, |name| {
            holders
                .get(&place(name))
                .is_some_and(|&holder| images[holder].bytes != images[index].bytes)
        });
        holders.entry(place(&name)).or_insert(index);
        images[index].name = name;
    }
}
