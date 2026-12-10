mod lut;
mod scatter;

pub(crate) use scatter::{refracts, scatters};

use rikka_spirv::PackedShader;

pub(crate) const KERNELS: [PackedShader; 2] =
    [shaders_3d::PBR_BRDF_COMP, shaders_3d::SCATTER_BLUR_COMP];
