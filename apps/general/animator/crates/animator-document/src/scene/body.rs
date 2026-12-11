use std::path::PathBuf;

use animator_cloth::FigurePhysics;
use animator_fluid::{EmitterFile, EmitterId, FluidSettings, Gravity, Wetness};
use animator_garment::GarmentFile;
use animator_look::{LookFile, shared_library};
use animator_motion::{CameraFile, TakeFile};
use animator_prop::{BuiltinModel, PropSource};
use animator_sound::ArrangementFile;
use animator_wind::WindFile;
use rikka_model_core::ModelFile;
use rikka_model_core::glam::Vec3;
use rikka_physics_tailor::ClothSettings;
use serde::{Deserialize, Serialize};

use super::{
    FigureRecord, OutputSize, PlacedCamera, PlacedProp, ReferenceVideo, Scene, SceneSettings,
};
use crate::error::{Error, Result};
use crate::prop::PropBody;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FileEntry {
    pub(super) path: PathBuf,
    pub(super) relative: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FigureBody {
    name: String,
    model: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    member: Option<String>,
    take: TakeFile,
    cloth: ClothSettings,
    #[serde(default, skip_serializing_if = "FigurePhysics::is_default")]
    physics: FigurePhysics,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PropEntry {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    member: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    builtin: Option<BuiltinModel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    garment: Option<GarmentFile>,
    record: PropBody,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraEntry {
    name: String,
    record: PropBody,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputBody {
    width: u32,
    height: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LiquidBody {
    particle_size: f32,
    capacity: u32,
    drying: Option<f32>,
    gravity: Option<[f32; 3]>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceBody {
    path: PathBuf,
    start: f64,
    opacity: f32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsBody {
    output: OutputBody,
    physics: bool,
    liquid: LiquidBody,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SceneBody {
    pub(super) files: Vec<FileEntry>,
    figures: Vec<FigureBody>,
    camera: Option<CameraFile>,
    look: LookFile,
    emitters: Vec<EmitterFile>,
    wind: WindFile,
    stage: Option<PropEntry>,
    accessories: Vec<PropEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cameras: Vec<CameraEntry>,
    sound: ArrangementFile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reference: Option<ReferenceBody>,
    settings: SettingsBody,
}

impl SceneBody {
    pub(super) fn from_scene(scene: &Scene, files: Vec<FileEntry>) -> Self {
        Self {
            files,
            figures: scene
                .figures
                .iter()
                .map(|figure| FigureBody {
                    name: figure.name.clone(),
                    model: figure.model.clone(),
                    member: figure.member.clone(),
                    take: TakeFile::from_take(&figure.take),
                    cloth: figure.cloth.clone(),
                    physics: figure.physics,
                })
                .collect(),
            camera: scene.camera.as_ref().map(CameraFile::from_motion),
            look: LookFile::from_look(&scene.look),
            emitters: scene
                .emitters
                .iter()
                .map(EmitterFile::from_emitter)
                .collect(),
            wind: WindFile::from_motion(&scene.wind),
            stage: scene.stage.as_ref().map(PropEntry::from_prop),
            accessories: scene.accessories.iter().map(PropEntry::from_prop).collect(),
            cameras: scene
                .cameras
                .iter()
                .map(|camera| CameraEntry {
                    name: camera.name.clone(),
                    record: PropBody::from_record(&camera.record),
                })
                .collect(),
            sound: ArrangementFile::from_arrangement(&scene.sound),
            reference: scene.reference.as_ref().map(|reference| ReferenceBody {
                path: reference.path.clone(),
                start: reference.start,
                opacity: reference.opacity,
            }),
            settings: SettingsBody::from_settings(&scene.settings),
        }
    }

    pub(super) fn scene(self) -> Result<Scene> {
        Ok(Scene {
            figures: self
                .figures
                .into_iter()
                .map(|figure| {
                    Ok(FigureRecord {
                        take: figure.take.take()?,
                        name: figure.name,
                        model: figure.model,
                        member: figure.member,
                        cloth: figure.cloth,
                        physics: figure.physics,
                    })
                })
                .collect::<Result<_>>()?,
            camera: self.camera.map(|camera| camera.motion()).transpose()?,
            look: self.look.look(shared_library())?,
            emitters: self
                .emitters
                .iter()
                .zip(0..)
                .map(|(emitter, number)| emitter.emitter(EmitterId(number)))
                .collect::<Result<_, _>>()?,
            wind: self.wind.motion()?,
            stage: self.stage.map(PropEntry::prop).transpose()?,
            accessories: self
                .accessories
                .into_iter()
                .map(PropEntry::prop)
                .collect::<Result<_>>()?,
            cameras: self
                .cameras
                .into_iter()
                .map(|camera| {
                    Ok(PlacedCamera {
                        name: camera.name,
                        record: camera.record.record()?,
                    })
                })
                .collect::<Result<_>>()?,
            sound: self.sound.arrangement()?,
            reference: self.reference.map(ReferenceBody::reference).transpose()?,
            settings: self.settings.settings()?,
        })
    }
}

impl PropEntry {
    fn from_prop(prop: &PlacedProp) -> Self {
        let file = prop.source.file();
        Self {
            name: prop.name.clone(),
            model: file.map(|file| file.path().to_path_buf()),
            member: file.and_then(ModelFile::member).map(str::to_owned),
            builtin: prop.source.builtin().copied(),
            garment: prop.source.garment().map(GarmentFile::from_garment),
            record: PropBody::from_record(&prop.record),
        }
    }

    fn prop(self) -> Result<PlacedProp> {
        let source = match (self.model, self.builtin, self.garment) {
            (Some(path), None, None) => PropSource::File(ModelFile::from_parts(path, self.member)),
            (Some(path), None, Some(garment)) => {
                PropSource::Garment(garment.garment(ModelFile::from_parts(path, self.member))?)
            }
            (None, Some(builtin), None) if self.member.is_none() => {
                builtin.validate()?;
                PropSource::Builtin(builtin)
            }
            _ => return Err(Error::PropSource(self.name)),
        };
        Ok(PlacedProp {
            name: self.name,
            source,
            record: self.record.record()?,
        })
    }
}

impl ReferenceBody {
    fn reference(self) -> Result<ReferenceVideo> {
        let reference = ReferenceVideo {
            path: self.path,
            start: self.start,
            opacity: self.opacity,
        };
        match reference.is_valid() {
            true => Ok(reference),
            false => Err(Error::InvalidReference),
        }
    }
}

impl SettingsBody {
    fn from_settings(settings: &SceneSettings) -> Self {
        let liquid = &settings.liquid;
        Self {
            output: OutputBody {
                width: settings.output.width,
                height: settings.output.height,
            },
            physics: settings.physics,
            liquid: LiquidBody {
                particle_size: liquid.particle_size,
                capacity: liquid.capacity,
                drying: match liquid.wetness {
                    Wetness::Off => None,
                    Wetness::On { drying } => Some(drying),
                },
                gravity: match liquid.gravity {
                    Gravity::Earth => None,
                    Gravity::Custom(pull) => Some(pull.to_array()),
                },
            },
        }
    }

    fn settings(self) -> Result<SceneSettings> {
        let OutputBody { width, height } = self.output;
        if width == 0 || height == 0 {
            return Err(Error::InvalidOutput { width, height });
        }
        let liquid = self.liquid;
        if !FluidSettings::PARTICLE_SIZES.contains(&liquid.particle_size) {
            return Err(Error::InvalidLiquid("particle_size"));
        }
        if !FluidSettings::CAPACITIES.contains(&liquid.capacity) {
            return Err(Error::InvalidLiquid("capacity"));
        }
        if liquid
            .drying
            .is_some_and(|drying| !FluidSettings::DRYING_SECONDS.contains(&drying))
        {
            return Err(Error::InvalidLiquid("drying"));
        }
        if liquid
            .gravity
            .is_some_and(|pull| pull.iter().any(|axis| !axis.is_finite()))
        {
            return Err(Error::InvalidLiquid("gravity"));
        }
        Ok(SceneSettings {
            output: OutputSize { width, height },
            physics: self.physics,
            liquid: FluidSettings {
                particle_size: liquid.particle_size,
                capacity: liquid.capacity,
                wetness: match liquid.drying {
                    None => Wetness::Off,
                    Some(drying) => Wetness::On { drying },
                },
                gravity: match liquid.gravity {
                    None => Gravity::Earth,
                    Some(pull) => Gravity::Custom(Vec3::from_array(pull)),
                },
            },
        })
    }
}
