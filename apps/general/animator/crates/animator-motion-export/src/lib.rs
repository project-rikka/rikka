mod camera;
mod channels;
mod company;
mod empty;
mod error;
mod figure;
mod format;
mod light;
mod performance;
mod prop;
mod scene;
mod source;
mod vmd;
mod vrma;

use std::path::{Path, PathBuf};

use rikka_model::mmd::Pmx;
use rikka_model::{Export, Warning, registry};

pub use error::{Error, Result};
pub use figure::Baked;
pub use format::{MotionFormat, PieceKind, Reason};
pub use source::{
    EmitterSource, FigureSource, LookSource, Piece, PropSource, SceneSource, is_humanoid,
};

use company::Company;
use light::Lit;
use performance::{Actor, Performance};
use prop::Placements;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub meshes: bool,
}

#[derive(Debug)]
pub struct Exported {
    pub path: PathBuf,
    pub warnings: Vec<Warning>,
}

pub fn bake(piece: &Piece, format: MotionFormat, options: Options) -> Result<Baked> {
    format
        .holds(piece.kind())
        .map_err(|reason| Error::Unsupported {
            format: format.name(),
            reason,
        })?;
    match piece {
        Piece::Camera { camera, figures } => {
            let frames = camera::frames(camera, figures);
            let followed = camera::followed(camera);
            let company = Company::of(figures, frames, |figure| followed.contains(&figure.name));
            match format {
                MotionFormat::Vmd => vmd::camera(camera, &company, frames),
                _ => camera::animated(camera, &company, frames),
            }
        }
        Piece::Figure { figure, figures } => {
            if figure.take.is_still() || figure.playback.is_none() {
                return Err(Error::NoMotion);
            }
            let cast: Vec<FigureSource> = std::iter::once(FigureSource::clone(figure))
                .chain(
                    figures
                        .iter()
                        .filter(|other| other.name != figure.name)
                        .cloned(),
                )
                .collect();
            let frames = company::last_carried_frame(&cast, &figure.name) as usize + 1;
            let company = Company::of(&cast, frames, |member| member.name == figure.name);
            let performance = company
                .performance_of(&figure.name)
                .ok_or(Error::NoMotion)?;
            match format {
                MotionFormat::Vmd => vmd::figure(figure, performance),
                MotionFormat::Vrma => vrma::figure(figure, performance),
                MotionFormat::Bvh => Ok(figure::posed(
                    &figure.name,
                    &figure.model,
                    performance,
                    false,
                )),
                MotionFormat::Gltf | MotionFormat::Glb | MotionFormat::Fbx => Ok(figure::posed(
                    &figure.name,
                    &figure.model,
                    performance,
                    options.meshes,
                )),
            }
        }
        Piece::Prop {
            prop,
            figures,
            items,
        } => baked_prop(prop, items, figures, format, options),
        Piece::Look { look, figures } => {
            let frames = light::frames(look, figures);
            let followed = look
                .camera
                .as_deref()
                .map(camera::followed)
                .unwrap_or_default();
            let company = Company::focusing(
                figures,
                frames,
                |figure| followed.contains(&figure.name),
                look.focus.as_deref(),
            );
            let lit = Lit::of(look, &company, frames)?;
            match format {
                MotionFormat::Vmd => vmd::light(&lit.leading(), lit.warnings),
                _ if lit.is_dark() => Err(Error::NoMotion),
                _ => Ok(lit.model(format)),
            }
        }
        Piece::Emitter { emitter, figures } => {
            let frames = empty::emitter_frames(emitter, figures);
            let anchored = empty::anchor_figures(emitter);
            let company = Company::of(figures, frames, |figure| anchored.contains(&figure.name));
            Ok(empty::emitter(emitter, &company, frames))
        }
        Piece::Wind(motion) => Ok(empty::wind(motion, empty::wind_frames(motion))),
        Piece::Scene(source) => scene::scene(source, format, options),
    }
}

fn baked_prop(
    prop: &PropSource,
    items: &[PropSource],
    figures: &[FigureSource],
    format: MotionFormat,
    options: Options,
) -> Result<Baked> {
    if !prop::is_moving(prop) {
        return Err(Error::NoMotion);
    }
    let frames = prop::frames(prop, items, figures);
    let anchored = prop::anchor_figures(prop, items);
    let company = Company::of(figures, frames, |figure| anchored.contains(&figure.name));
    let performance = Performance::of(&Actor::prop(prop), frames);
    let placements = Placements::of(prop, items, &company, &performance, frames);
    match format {
        MotionFormat::Vmd => {
            let pmx = prop
                .model
                .extensions
                .get::<Pmx>()
                .ok_or(Error::Unsupported {
                    format: format.name(),
                    reason: Reason::NeedsMmdModel,
                })?;
            let placement = placements.world_transforms();
            Ok(vmd::prop(&vmd::Puppet {
                model: &prop.model,
                pmx,
                faces: &prop.faces,
                performance: &performance,
                visible: &placements.visible,
                placement: Some(&placement),
            }))
        }
        MotionFormat::Bvh | MotionFormat::Vrma => {
            let mut baked = prop::rooted(prop, &performance, &placements.worlds);
            if channels::changes(&placements.visible) {
                baked.warnings.push(Warning::Unsupported(format!(
                    "{} cannot hide a skeleton, so the visibility keys are left out",
                    format.name()
                )));
            }
            Ok(baked)
        }
        MotionFormat::Gltf | MotionFormat::Glb | MotionFormat::Fbx => Ok(prop::wrapped(
            prop,
            &performance,
            &placements.world_transforms(),
            &placements.visible,
            options.meshes,
        )),
    }
}

pub fn export(
    piece: &Piece,
    format: MotionFormat,
    options: Options,
    path: &Path,
) -> Result<Exported> {
    let Baked {
        model,
        mut warnings,
    } = bake(piece, format, options)?;
    let path = rikka_fs::with_extension(path, format.extension());
    warnings.extend(Export::new(&model, registry()).to_file(&path)?);
    Ok(Exported { path, warnings })
}
