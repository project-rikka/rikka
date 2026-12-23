use std::sync::Arc;

use rikka_model::mmd::Vmd;
use rikka_model::{Error, Import, Member, Model, ModelFile, registry};
use rikka_model_gpu::{Prepared, UploadOptions};
use rikka_types::CancelToken;

use crate::screen::figure::scene::Shared;

#[derive(Debug)]
pub(crate) enum Purpose {
    Motion,
    Figure(Option<Arc<Model>>),
}

#[derive(Debug)]
pub(crate) enum Loaded {
    Motion(Arc<Model>),
    Figure(Shown),
}

#[derive(Debug)]
pub(crate) struct Shown {
    pub(crate) prepared: Prepared,
    pub(crate) members: Vec<Member>,
    pub(crate) member: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct Load {
    pub(crate) file: ModelFile,
    pub(crate) read: Result<Loaded, Error>,
}

pub(crate) fn read(
    file: ModelFile,
    known: Vec<Member>,
    purpose: Purpose,
    scene: &Shared,
    cancel: CancelToken,
) -> Load {
    let read = open(&file, known, purpose, scene, cancel);
    Load { file, read }
}

fn members_of(
    file: &ModelFile,
    known: Vec<Member>,
    cancel: &CancelToken,
) -> Result<(Vec<Member>, Option<usize>), Error> {
    if let Some(name) = file.member()
        && let Some(member) = known.iter().position(|member| member.name == name)
    {
        return Ok((known, Some(member)));
    }
    let registry = registry();
    let Some(container) = registry.container_for(file.path()) else {
        return Ok((Vec::new(), None));
    };
    let members = container.members(file.path(), cancel)?;
    let entries = members.entries().to_vec();
    let member = match file.member() {
        Some(name) => entries.iter().position(|member| member.name == name),
        None => members.preferred().or((!entries.is_empty()).then_some(0)),
    };
    Ok((entries, member))
}

fn open(
    file: &ModelFile,
    known: Vec<Member>,
    purpose: Purpose,
    scene: &Shared,
    cancel: CancelToken,
) -> Result<Loaded, Error> {
    let (members, member) = members_of(file, known, &cancel)?;
    let chosen = match member {
        Some(member) => file.clone().with_member(&members[member].name),
        None => file.clone(),
    };
    let mut model = Import::file(&chosen, registry()).cancel(cancel).run()?;
    let Purpose::Figure(motion) = purpose else {
        return Ok(Loaded::Motion(Arc::new(model)));
    };
    if let Some(vmd) = motion
        .as_deref()
        .and_then(|motion| motion.extensions.get::<Vmd>())
    {
        model.animations.push(vmd.animation(&model));
    }
    let mut prepared = Prepared::new(Arc::new(model), &UploadOptions::default());
    let uploads = scene.lock().uploads();
    if let Some(uploads) = uploads {
        prepared.create_textures(&uploads);
    }
    Ok(Loaded::Figure(Shown {
        prepared,
        members,
        member,
    }))
}
