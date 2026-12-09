use crate::error::Result;
use crate::importer::{ImportCtx, Input};
use crate::model::Model;

pub trait Companion: Send + Sync + 'static {
    fn complete(&self, model: &mut Model, input: &Input<'_>, ctx: &mut ImportCtx<'_>)
    -> Result<()>;
}
