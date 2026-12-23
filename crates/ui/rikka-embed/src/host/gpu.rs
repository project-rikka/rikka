use std::fs::OpenOptions;

use rikka_compositor_server::DisplayHandle;
use rikka_compositor_surface::{DmabufFeedback, DmabufTranche, Surfaces, TrancheFlags};
use rikka_compositor_types::{Format, Fourcc, Modifier};
use rikka_picture::SharedGpu;
use rustix::fs::makedev;

use crate::host::Host;

pub(super) fn offer(
    display: &DisplayHandle<Host>,
    surfaces: &mut Surfaces,
    gpu: Option<&SharedGpu>,
) {
    let Some(gpu) = gpu else {
        return tracing::info!("no GPU to share, embedded windows draw in software");
    };
    let Some((major, minor)) = gpu.render_node else {
        return;
    };
    let formats: Vec<Format> = gpu
        .texture_formats
        .iter()
        .map(|format| Format {
            fourcc: Fourcc(format.fourcc),
            modifier: Modifier(format.modifier),
        })
        .collect();
    if formats.is_empty() {
        return;
    }
    let device = makedev(major, minor);
    let sampled = DmabufTranche {
        device,
        flags: TrancheFlags::SAMPLING,
        formats,
    };
    match DmabufFeedback::new(device, vec![sampled]) {
        Ok(feedback) => {
            surfaces.enable_dmabuf(display, feedback);
        }
        Err(error) => return tracing::warn!(%error, "cannot take embedded GPU buffers"),
    }
    let Some(path) = gpu.render_node_path() else {
        return;
    };
    let opened = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|error| error.to_string())
        .and_then(|node| {
            surfaces
                .enable_syncobj(display, node.into())
                .map_err(|error| error.to_string())
        });
    if let Err(error) = opened {
        tracing::info!(error, "embedded windows go without explicit sync");
    }
}
