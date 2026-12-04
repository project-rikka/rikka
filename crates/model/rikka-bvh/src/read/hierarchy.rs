use std::mem::size_of;

use rikka_model_core::glam::Vec3;
use rikka_model_core::{Error, ImportCtx, Result};

use super::tokens::Tokens;
use crate::channel::Channel;

const END_SUFFIX: &str = "_end";

#[derive(Clone, Debug)]
pub(super) struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub offset: Vec3,
    pub channels: Vec<Channel>,
}

#[derive(Clone, Debug)]
pub(super) struct Hierarchy {
    pub joints: Vec<Joint>,
    pub motion: bool,
}

impl Hierarchy {
    pub(super) fn channel_count(&self) -> usize {
        self.joints.iter().map(|joint| joint.channels.len()).sum()
    }
}

pub(super) fn parse(tokens: &mut Tokens<'_>, ctx: &mut ImportCtx<'_>) -> Result<Hierarchy> {
    tokens.expect("HIERARCHY")?;
    let mut joints: Vec<Joint> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut motion = false;
    while let Some(word) = tokens.next() {
        let Some(&current) = open.last() else {
            if word.eq_ignore_ascii_case(b"ROOT") {
                begin(tokens, ctx, &mut joints, &mut open, None)?;
                continue;
            }
            if word.eq_ignore_ascii_case(b"MOTION") {
                motion = true;
                break;
            }
            return Err(tokens.damaged("expected \"ROOT\" or \"MOTION\"", Some(word)));
        };
        if word.eq_ignore_ascii_case(b"OFFSET") {
            joints[current].offset = offset(tokens)?;
        } else if word.eq_ignore_ascii_case(b"CHANNELS") {
            joints[current].channels = channels(tokens, ctx)?;
        } else if word.eq_ignore_ascii_case(b"JOINT") {
            begin(tokens, ctx, &mut joints, &mut open, Some(current))?;
        } else if word.eq_ignore_ascii_case(b"End") {
            tokens.expect("Site")?;
            let name = format!("{}{END_SUFFIX}", joints[current].name);
            ctx.charge((size_of::<Joint>() + name.len()) as u64)?;
            tokens.expect("{")?;
            tokens.expect("OFFSET")?;
            let offset = offset(tokens)?;
            tokens.expect("}")?;
            joints.push(Joint {
                name,
                parent: Some(current),
                offset,
                channels: Vec::new(),
            });
        } else if word == b"}" {
            open.pop();
        } else {
            return Err(tokens.damaged(
                "expected \"OFFSET\", \"CHANNELS\", \"JOINT\", \"End Site\" or \"}\"",
                Some(word),
            ));
        }
    }
    if !open.is_empty() {
        return Err(tokens.damaged("expected \"}\"", None));
    }
    if joints.is_empty() {
        return Err(tokens.damaged("expected \"ROOT\"", None));
    }
    Ok(Hierarchy { joints, motion })
}

fn begin(
    tokens: &mut Tokens<'_>,
    ctx: &mut ImportCtx<'_>,
    joints: &mut Vec<Joint>,
    open: &mut Vec<usize>,
    parent: Option<usize>,
) -> Result<()> {
    let line = tokens.rest_of_line();
    let (line, opened) = match line.strip_suffix(b"{") {
        Some(name) => (name.trim_ascii_end(), true),
        None => (line, false),
    };
    let name = match line.is_empty() {
        true => format!("joint{}", joints.len()),
        false => String::from_utf8_lossy(line).into_owned(),
    };
    ctx.charge((size_of::<Joint>() + name.len()) as u64)?;
    if !opened {
        tokens.expect("{")?;
    }
    open.push(joints.len());
    joints.push(Joint {
        name,
        parent,
        offset: Vec3::ZERO,
        channels: Vec::new(),
    });
    Ok(())
}

fn offset(tokens: &mut Tokens<'_>) -> Result<Vec3> {
    let mut offset = Vec3::ZERO;
    for axis in 0..3 {
        let value: f32 = tokens.value("an offset")?;
        if !value.is_finite() {
            return Err(Error::Damaged(format!(
                "line {}: an offset is not finite",
                tokens.line()
            )));
        }
        offset[axis] = value;
    }
    Ok(offset)
}

fn channels(tokens: &mut Tokens<'_>, ctx: &mut ImportCtx<'_>) -> Result<Vec<Channel>> {
    let count: u64 = tokens.value("a channel count")?;
    let mut channels = Vec::new();
    for _ in 0..count {
        ctx.charge(size_of::<Channel>() as u64)?;
        let word = tokens.next();
        let channel = word
            .and_then(Channel::parse)
            .ok_or_else(|| tokens.damaged("expected a channel name", word))?;
        channels.push(channel);
    }
    Ok(channels)
}
