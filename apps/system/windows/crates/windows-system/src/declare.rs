use rikka_nix::{AttrPath, Document, Draft, Expr, FromNix, Module};

use crate::error::{Error, Result};

pub(crate) fn value(
    draft: &mut Draft,
    home: Module,
    path: &AttrPath,
    value: impl Into<Expr>,
) -> Result<bool> {
    let value = value.into();
    let mut owner = home;
    for module in Module::ALL {
        match read::<Expr>(draft, module, path)? {
            Some(declared) if declared == value => return Ok(false),
            Some(_) => {
                owner = module;
                break;
            }
            None => {}
        }
    }
    write(draft, owner, path, |document| document.set(path, value))?;
    Ok(true)
}

pub(crate) fn list_item(
    draft: &mut Draft,
    home: Module,
    path: &AttrPath,
    item: &str,
) -> Result<bool> {
    for module in Module::ALL {
        let items = read::<Vec<Expr>>(draft, module, path)?.unwrap_or_default();
        if items.iter().any(|declared| declared.as_str() == Some(item)) {
            return Ok(false);
        }
    }
    write(draft, home, path, |document| document.include(path, item))?;
    Ok(true)
}

pub(crate) fn line(draft: &mut Draft, home: Module, path: &AttrPath, line: &str) -> Result<bool> {
    for module in Module::ALL {
        let text = read::<String>(draft, module, path)?.unwrap_or_default();
        if text.lines().any(|declared| declared.trim() == line) {
            return Ok(false);
        }
    }
    let mut text = read::<String>(draft, home, path)?.unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
    write(draft, home, path, |document| document.set(path, text))?;
    Ok(true)
}

fn read<T: FromNix>(draft: &Draft, module: Module, path: &AttrPath) -> Result<Option<T>> {
    draft
        .edited(module)
        .get::<T>(path)
        .map_err(|source| Error::Read {
            module,
            path: path.to_string(),
            source: source.into(),
        })
}

fn write<E: Into<rikka_nix::Error>>(
    draft: &mut Draft,
    module: Module,
    path: &AttrPath,
    edit: impl FnOnce(&mut Document) -> Result<(), E>,
) -> Result<()> {
    edit(draft.edited_mut(module)).map_err(|source| Error::Write {
        module,
        path: path.to_string(),
        source: source.into(),
    })
}
