use std::str::FromStr;

use anyhow::{Context, Error, Result, bail};

use crate::shipped::Component;
use crate::tree;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Share {
    pub(crate) index: usize,
    count: usize,
}

impl Share {
    pub(crate) fn programs(
        self,
        components: impl Iterator<Item = &'static Component>,
    ) -> Vec<&'static str> {
        components
            .flat_map(|component| tree::programs(&component.contents()).collect::<Vec<_>>())
            .enumerate()
            .filter(|(at, _)| at % self.count == self.index)
            .map(|(_, program)| program)
            .collect()
    }
}

impl FromStr for Share {
    type Err = Error;

    fn from_str(text: &str) -> Result<Share> {
        let (index, count) = text
            .split_once('/')
            .with_context(|| format!("{text} is not INDEX/COUNT"))?;
        let share = Share {
            index: index.parse()?,
            count: count.parse()?,
        };
        if share.index >= share.count {
            bail!("{text} names no part");
        }
        Ok(share)
    }
}
