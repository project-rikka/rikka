mod channel;
mod read;
mod write;

use rikka_model_core::CoordinateSystem;
use rikka_model_core::Model;
use rikka_model_core::Result;
use rikka_model_core::{Confidence, ImportCtx, Importer, ImporterInfo, Input};
use rikka_model_core::{ExportCtx, Exporter, ExporterInfo, Supports};

const NAME: &str = "BVH";

const BVH_UNIT_SCALE: f32 = 0.01;

const BVH_COORDINATES: CoordinateSystem = CoordinateSystem::CANONICAL;

#[derive(Clone, Copy, Debug, Default)]
pub struct BvhImporter;

impl Importer for BvhImporter {
    fn info(&self) -> ImporterInfo {
        ImporterInfo {
            name: NAME,
            extensions: &["bvh"],
        }
    }

    fn sniff(&self, head: &[u8]) -> Confidence {
        read::sniff(head)
    }

    fn read(&self, input: &Input<'_>, ctx: &mut ImportCtx<'_>) -> Result<Model> {
        read::read(input, ctx)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BvhExporter;

impl Exporter for BvhExporter {
    fn info(&self) -> ExporterInfo {
        ExporterInfo {
            name: NAME,
            extensions: &["bvh"],
            supports: Supports::none().animations(true),
        }
    }

    fn write(&self, model: &Model, ctx: &mut ExportCtx<'_>) -> Result<Vec<u8>> {
        write::write(model, ctx)
    }
}
