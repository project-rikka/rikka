use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_file_kind::{Extent, Media};
use rikka_svg::Svg;
use rikka_ui::{
    Align, Element, ImageSource, Label, MaterialSymbol, Space, Styled, View, motion, palette,
    spawn_blocking, tr,
};
use rikka_widgets::{Zoom, container, row, spinner, status_page};

use crate::canvas::Canvas;
use crate::readout::{readout, tool};
use crate::view::FileView;
use crate::wording;

pub(crate) const PROXY_SIDE: u32 = 2560;

#[derive(Clone, Debug)]
pub(crate) enum Proxy {
    Unneeded,
    Making,
    Made { source: ImageSource, width: u32 },
    Vector,
}

#[derive(Clone, Debug)]
pub(crate) struct Drawn {
    pub(crate) source: ImageSource,
    pub(crate) extent: Extent,
    pub(crate) proxy: Proxy,
    pub(crate) previous: Option<ImageSource>,
}

impl Drawn {
    fn whole(source: ImageSource, extent: Extent) -> Self {
        Self {
            source,
            extent,
            proxy: Proxy::Unneeded,
            previous: None,
        }
    }

    fn file(path: &Path, stamp: u64, extent: Extent) -> Self {
        Self {
            proxy: match extent.width.max(extent.height) > PROXY_SIDE {
                true => Proxy::Making,
                false => Proxy::Unneeded,
            },
            ..Self::whole(ImageSource::file_at(path, stamp), extent)
        }
    }

    fn shown(&self) -> &ImageSource {
        match &self.proxy {
            Proxy::Made { source, .. } => source,
            Proxy::Unneeded | Proxy::Making | Proxy::Vector => &self.source,
        }
    }
}

#[derive(Debug)]
enum PictureState {
    Making,
    Drawn(Drawn),
    Failed(Label),
}

#[derive(Clone, Debug)]
enum Origin {
    File { path: PathBuf, media: Media },
    Document(Arc<[u8]>),
}

#[derive(Debug)]
pub(crate) struct Picture {
    origin: Origin,
    state: PictureState,
    zoom: Zoom,
    request: u64,
}

impl Picture {
    pub(crate) fn open(path: &Path, media: Media) -> Self {
        Self::made_from(Origin::File {
            path: path.to_path_buf(),
            media,
        })
    }

    pub(crate) fn drawing(document: Arc<[u8]>) -> Self {
        Self::made_from(Origin::Document(document))
    }

    fn made_from(origin: Origin) -> Self {
        Self {
            state: origin
                .at_once()
                .map_or(PictureState::Making, PictureState::Drawn),
            origin,
            zoom: Zoom::Fit,
            request: 0,
        }
    }

    pub(crate) fn start(&mut self) {
        self.request += 1;
        if self.origin.at_once().is_some() {
            self.reduce();
            return;
        }
        let request = self.request;
        let origin = self.origin.clone();
        spawn_blocking(
            move || origin.make(),
            move |view: &mut FileView, made: Result<Drawn, Label>| {
                view.on_picture(|picture| picture.made(request, made));
            },
        );
    }

    pub(crate) fn reload(&mut self, path: &Path, media: Media) {
        self.remake(Origin::File {
            path: path.to_path_buf(),
            media,
        });
    }

    pub(crate) fn redraw(&mut self, document: Arc<[u8]>) {
        self.remake(Origin::Document(document));
    }

    fn remake(&mut self, origin: Origin) {
        self.origin = origin;
        if let Some(drawn) = self.origin.at_once() {
            self.show(drawn);
        }
        self.start();
    }

    fn made(&mut self, request: u64, made: Result<Drawn, Label>) -> bool {
        if request != self.request {
            return false;
        }
        match made {
            Ok(drawn) => {
                self.show(drawn);
                self.reduce();
            }
            Err(reason) => self.state = PictureState::Failed(reason),
        }
        true
    }

    fn show(&mut self, drawn: Drawn) {
        let previous = match &self.state {
            PictureState::Drawn(before) => Some(before.shown().clone()),
            PictureState::Making | PictureState::Failed(_) => None,
        };
        self.state = PictureState::Drawn(Drawn { previous, ..drawn });
    }

    fn reduce(&self) {
        let (
            Origin::File { path, .. },
            PictureState::Drawn(Drawn {
                proxy: Proxy::Making,
                ..
            }),
        ) = (&self.origin, &self.state)
        else {
            return;
        };
        let path = path.clone();
        let request = self.request;
        spawn_blocking(
            move || proxy_of(&path),
            move |view: &mut FileView, proxy: Proxy| {
                view.on_picture(|picture| picture.reduced(request, proxy));
            },
        );
    }

    fn reduced(&mut self, request: u64, proxy: Proxy) -> bool {
        match &mut self.state {
            PictureState::Drawn(drawn) if request == self.request => {
                drawn.proxy = proxy;
                true
            }
            _ => false,
        }
    }

    pub(crate) fn zoomed(&mut self, zoom: Zoom) -> bool {
        let changed = self.zoom != zoom;
        self.zoom = zoom;
        if let PictureState::Drawn(drawn) = &mut self.state {
            drawn.previous = None;
        }
        changed
    }

    pub(crate) fn stage(&self) -> Element {
        match &self.state {
            PictureState::Making => motion::swap("making", container(spinner()).center().grow(1.0)),
            PictureState::Drawn(drawn) => motion::swap(
                "canvas",
                Element::new(Canvas {
                    drawn: drawn.clone(),
                    zoom: self.zoom,
                })
                .grow(1.0),
            ),
            PictureState::Failed(reason) => motion::swap(
                "failed",
                status_page(MaterialSymbol::BROKEN_IMAGE, reason.clone()).grow(1.0),
            ),
        }
    }

    pub(crate) fn detail(&self) -> Option<Element> {
        if !matches!(self.state, PictureState::Drawn(_)) {
            return None;
        }
        let step = |symbol, zoom: Zoom| {
            tool(
                symbol,
                move |view: &mut FileView| view.on_picture(|picture| picture.zoomed(zoom)),
                self.zoom != zoom,
            )
        };

        Some(
            row! {
                readout(self.reading(), palette().text_muted);
                step(MaterialSymbol::FIT_SCREEN, Zoom::Fit);
                step(MaterialSymbol::CENTER_FOCUS_WEAK, Zoom::Scale(1.0));
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .build(),
        )
    }

    fn reading(&self) -> Label {
        match self.zoom {
            Zoom::Fit => tr!("file-view.zoom.fit"),
            Zoom::Scale(scale) => Label::from(format!("{:.0}%", scale * 100.0)),
        }
    }
}

impl Origin {
    fn at_once(&self) -> Option<Drawn> {
        match self {
            Origin::File { path, media } if !media.format.is_photoshop() => {
                Some(Drawn::file(path, media.stamp, media.extent?))
            }
            Origin::File { .. } | Origin::Document(_) => None,
        }
    }

    fn make(&self) -> Result<Drawn, Label> {
        match self {
            Origin::File { path, media } if media.format.is_photoshop() => flattened(path),
            Origin::File { path, media } => probed(path, media.stamp),
            Origin::Document(document) => measured(document),
        }
    }
}

fn flattened(path: &Path) -> Result<Drawn, Label> {
    let flat = rikka_psd_flatten::flatten(path).map_err(|error| match error {
        rikka_psd_flatten::Error::TooLarge { width, height } => wording::too_large(width, height),
        error => wording::unreadable(&error),
    })?;
    let source = ImageSource::Rgba {
        width: flat.width,
        height: flat.height,
        pixels: flat.pixels,
    };
    let extent = Extent {
        width: flat.width,
        height: flat.height,
    };
    Ok(Drawn::whole(source, extent))
}

fn probed(path: &Path, stamp: u64) -> Result<Drawn, Label> {
    let info = rikka_image::read(path)
        .probe()
        .map_err(|error| wording::unreadable(&error))?;
    let extent = Extent {
        width: info.width.max(1),
        height: info.height.max(1),
    };
    Ok(Drawn::file(path, stamp, extent))
}

fn measured(document: &Arc<[u8]>) -> Result<Drawn, Label> {
    let size = Svg::from_bytes(document)
        .map_err(|error| wording::unreadable(&error))?
        .size();
    let extent = Extent {
        width: size.width.round().max(1.0) as u32,
        height: size.height.round().max(1.0) as u32,
    };
    Ok(Drawn {
        proxy: Proxy::Vector,
        ..Drawn::whole(ImageSource::vector(Arc::clone(document)), extent)
    })
}

fn proxy_of(path: &Path) -> Proxy {
    let decoded = rikka_image::read(path)
        .decode()
        .and_then(|image| image.thumbnail(PROXY_SIDE, PROXY_SIDE));
    let Ok(image) = decoded else {
        return Proxy::Unneeded;
    };
    let (width, height) = image.dimensions();
    Proxy::Made {
        source: ImageSource::Rgba {
            width,
            height,
            pixels: Arc::from(image.into_rgba8()),
        },
        width,
    }
}
