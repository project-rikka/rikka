use libloading::os::windows::Library;

use super::SpirvTools;
use crate::ffi::load_beside;

const SPIRV_TOOLS: &str = "SPIRV-Tools-opt.dll";

fn resolve(library: &Library) -> Option<SpirvTools> {
    resolve_tools!(library)
}

pub(super) fn find() -> Result<SpirvTools, String> {
    let library = load_beside(SPIRV_TOOLS).map_err(|error| format!("{SPIRV_TOOLS}: {error}"))?;
    let tools =
        resolve(&library).ok_or_else(|| format!("{SPIRV_TOOLS} lacks the optimizer C API"))?;
    std::mem::forget(library);
    Ok(tools)
}
