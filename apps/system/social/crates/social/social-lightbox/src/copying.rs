use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_image::{Format, Png};
use rikka_ui::clipboard::publish;
use rikka_ui::{Action, Offer};

type Encoded = Result<Arc<[u8]>, String>;

pub fn copy_picture(
    load: impl FnOnce() -> Result<Arc<[u8]>, String> + Send + 'static,
    failed: Action<(String,)>,
) {
    spawn_blocking(
        move || load().and_then(|bytes| png_of(bytes).map_err(|error| error.to_string())),
        Handler::from_fn(move |reach, (png,): (Encoded,)| {
            let published =
                png.and_then(|png| publish(Offer::png(png)).map_err(|error| error.to_string()));
            match published {
                Ok(()) => skip_view(),
                Err(reason) => {
                    let message = tr!("lightbox.copy-failed", reason = reason.as_str());
                    failed.call(reach, (message.to_string(),));
                }
            }
            Some(())
        }),
    );
}

fn png_of(bytes: Arc<[u8]>) -> rikka_image::Result<Arc<[u8]>> {
    if rikka_image::read(&bytes[..]).probe()?.format == Format::Png {
        return Ok(bytes);
    }
    let png = rikka_image::read(&bytes[..]).decode()?.encode(Png)?;
    Ok(Arc::from(png))
}
