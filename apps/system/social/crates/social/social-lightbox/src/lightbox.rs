use std::rc::Rc;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_ui::Action;
use rikka_widgets::{column, row};

use crate::actions::{PictureActions, open_link};
use crate::chrome::{CHIP, backdrop, chip, hidden_while};
use crate::copying::copy_picture;
use crate::face::{Face, look};
use crate::picture::Picture;
use crate::stage::{Chrome, stage};

const STAGE: &str = "social-lightbox-stage";
const THUMB: f32 = 52.0;
const SAYING: f32 = 720.0;
const NOTICE: f32 = 560.0;
const FAILED_GLYPH: f32 = 48.0;

type Thumbnail = Rc<dyn Fn(usize) -> Option<ImageSource>>;

struct Header {
    face: Element,
    title: String,
    detail: String,
}

#[derive(Clone, Copy, Hash)]
enum Over {
    Nothing,
    Waiting,
    Failed,
}

pub struct Lightbox {
    picture: Picture,
    at: usize,
    count: usize,
    thumbnail: Option<Thumbnail>,
    header: Header,
    caption: Option<String>,
    link: Option<String>,
    notice: Option<Element>,
    show: Action<(usize,)>,
    save: Action,
    close: Action,
    failure: Action<(String,)>,
}

#[must_use]
pub fn lightbox(picture: Picture) -> Lightbox {
    Lightbox {
        picture,
        at: 0,
        count: 1,
        thumbnail: None,
        header: Header {
            face: Element::empty(),
            title: String::new(),
            detail: String::new(),
        },
        caption: None,
        link: None,
        notice: None,
        show: Action::default(),
        save: Action::default(),
        close: Action::default(),
        failure: Action::default(),
    }
}

impl Lightbox {
    #[must_use]
    pub fn album(mut self, at: usize, count: usize) -> Lightbox {
        self.count = count.max(1);
        self.at = at.min(self.count - 1);
        self
    }

    #[must_use]
    pub fn thumbnails(
        mut self,
        thumbnail: impl Fn(usize) -> Option<ImageSource> + 'static,
    ) -> Lightbox {
        self.thumbnail = Some(Rc::new(thumbnail));
        self
    }

    #[must_use]
    pub fn header(
        mut self,
        face: impl View,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> Lightbox {
        self.header = Header {
            face: face.build(),
            title: title.into(),
            detail: detail.into(),
        };
        self
    }

    #[must_use]
    pub fn caption(mut self, caption: Option<String>) -> Lightbox {
        self.caption = caption.filter(|caption| !caption.trim().is_empty());
        self
    }

    #[must_use]
    pub fn link(mut self, link: impl Into<String>) -> Lightbox {
        self.link = Some(link.into());
        self
    }

    #[must_use]
    pub fn notice(mut self, notice: Option<Element>) -> Lightbox {
        self.notice = notice;
        self
    }

    #[must_use]
    pub fn on_show<M>(mut self, show: impl IntoHandler<(usize,), (), M>) -> Lightbox {
        self.show = Action::new(show);
        self
    }

    #[must_use]
    pub fn on_save<M>(mut self, save: impl IntoHandler<(), (), M>) -> Lightbox {
        self.save = Action::new(save);
        self
    }

    #[must_use]
    pub fn on_close<M>(mut self, close: impl IntoHandler<(), (), M>) -> Lightbox {
        self.close = Action::new(close);
        self
    }

    #[must_use]
    pub fn on_failure<M>(mut self, failure: impl IntoHandler<(String,), (), M>) -> Lightbox {
        self.failure = Action::new(failure);
        self
    }

    fn actions(&self) -> PictureActions {
        let failure = self.failure.clone();
        PictureActions {
            copy: self.picture.bytes().map(|bytes| {
                Handler::new(move || {
                    let bytes = Arc::clone(&bytes);
                    copy_picture(move || Ok(bytes), failure.clone());
                    skip_view();
                })
            }),
            save: self.save.handler().cloned(),
            link: self.link.clone(),
        }
    }

    fn compose(self, zoomed: bool, zoom: Setter<Option<usize>>) -> Element {
        let actions = self.actions();
        let Lightbox {
            picture,
            at,
            count,
            thumbnail,
            header,
            caption,
            link,
            notice,
            show,
            close,
            ..
        } = self;
        let look = look(&picture);
        let over = match look.face {
            Face::Waiting => Over::Waiting,
            Face::Failed => Over::Failed,
            Face::Still(_) | Face::Moving(_) => Over::Nothing,
        };
        let strip = thumbnail
            .filter(|_| count > 1)
            .map(|thumbnail| strip(at, count, thumbnail, show.clone()));
        let chrome = Chrome {
            top: hidden_while(zoomed, top_bar(header, at, count, &actions, &close)).fill_width(),
            middle: middle(at, count, over, link.clone(), zoomed, &show),
            bottom: footer(caption, strip, notice, zoomed),
            gutter: gutter(count > 1),
        };
        let menu = actions.clone();
        let stage = stage(look.face, look.natural)
            .album(at, count)
            .with_underlay(look.under)
            .chrome(chrome)
            .menu(move || menu.menu())
            .on_zoom(Action::new(move |zoomed: bool| zoom(zoomed.then_some(at))))
            .on_copy(actions.copy.map(Action::new).unwrap_or_default())
            .on_dismiss(close.clone())
            .on_show(show)
            .build()
            .keyed(STAGE)
            .fill();
        backdrop(stage, close)
    }
}

impl std::fmt::Debug for Lightbox {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Lightbox")
            .field("picture", &self.picture)
            .field("at", &self.at)
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

impl View for Lightbox {
    fn build(self) -> Element {
        let at = self.at;
        local_state(None::<usize>, move |zoomed: Option<usize>, zoom| {
            self.compose(zoomed == Some(at), zoom)
        })
    }
}

fn top_bar(
    header: Header,
    at: usize,
    count: usize,
    actions: &PictureActions,
    close: &Action,
) -> Element {
    let counter = (count > 1).then(|| {
        motion::roll(
            at,
            text(tr!(
                "lightbox.shot-of",
                at = (at + 1) as i64,
                count = count as i64
            ))
            .caption()
            .muted()
            .tabular()
            .no_wrap(),
        )
    });
    let opened = actions.link.clone();
    row! {
        header.face;
        column! {
            text(header.title).label().semibold().no_wrap();
            row! {
                text(header.detail).caption().muted().no_wrap().min_width(0.0);
                counter;
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        chip(MaterialSymbol::CONTENT_COPY, actions.copy.clone())
            .tooltip(tr!("lightbox.copy-image"));
        if let Some(opened) = opened {
            chip(
                MaterialSymbol::OPEN_IN_NEW,
                Some(Handler::new(move || {
                    open_link(&opened);
                    skip_view();
                })),
            )
            .tooltip(tr!("lightbox.open-in-browser"));
        }
        if let Some(save) = actions.save.clone() {
            chip(MaterialSymbol::DOWNLOAD, Some(save)).tooltip(tr!("lightbox.save-image"));
        }
        chip(MaterialSymbol::CLOSE, close.handler().cloned()).tooltip(tr!("lightbox.close"));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::all(Space::NORMAL))
    .fill_width()
    .any()
}

fn middle(
    at: usize,
    count: usize,
    over: Over,
    link: Option<String>,
    zoomed: bool,
    show: &Action<(usize,)>,
) -> Element {
    let many = count > 1;
    let step = |forward: bool| {
        let (symbol, target, tip) = match forward {
            true => (
                MaterialSymbol::CHEVRON_RIGHT,
                Some(at + 1).filter(|next| *next < count),
                tr!("lightbox.next"),
            ),
            false => (
                MaterialSymbol::CHEVRON_LEFT,
                at.checked_sub(1),
                tr!("lightbox.previous"),
            ),
        };
        let press = target.filter(|_| show.is_set()).map(|target| {
            let show = show.clone();
            Handler::from_fn(move |reach, ()| show.call(reach, (target,)))
        });
        hidden_while(zoomed, chip(symbol, press).tooltip(tip)).width(CHIP)
    };
    let shown = match over {
        Over::Nothing => Element::empty(),
        Over::Waiting => spinner().any(),
        Over::Failed => failure(link),
    };
    row! {
        if many {
            step(false);
        }
        container(motion::swap(over, shown))
            .center()
            .grow(1.0)
            .fill_height()
            .min_width(0.0);
        if many {
            step(true);
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::NONE))
    .grow(1.0)
    .fill_width()
    .min_height(0.0)
    .any()
}

fn footer(
    caption: Option<String>,
    strip: Option<Element>,
    notice: Option<Element>,
    zoomed: bool,
) -> Element {
    let about = column! {
        if let Some(caption) = caption {
            motion::swap(
                caption.clone(),
                text(caption)
                    .caption()
                    .muted()
                    .align(TextAlign::Center)
                    .max_width(SAYING),
            );
        }
        strip;
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width();
    column! {
        hidden_while(zoomed, about).fill_width();
        if let Some(notice) = notice {
            motion::unfold(
                "notice",
                container(notice)
                    .radius(Corner::Item)
                    .clip_content()
                    .max_width(NOTICE)
                    .fill_width(),
            );
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::NONE,
        Space::NORMAL,
        Space::NORMAL,
        Space::NORMAL,
    ))
    .fill_width()
    .any()
}

fn strip(at: usize, count: usize, thumbnail: Thumbnail, show: Action<(usize,)>) -> Element {
    let cell = THUMB + 2.0 * Space::HAIR.px();
    let length = count as f32 * cell + (count - 1) as f32 * Space::SNUG.px();
    lazy_row(count, move |slot| tile(thumbnail(slot.index)))
        .uniform(Length::px(cell))
        .gap(Space::SNUG)
        .selected(at)
        .lit(true)
        .on_select(Handler::from_fn(move |reach, (index,): (usize,)| {
            show.call(reach, (index,))
        }))
        .height(Length::px(cell))
        .max_width(length)
        .fill_width()
        .any()
}

fn tile(source: Option<ImageSource>) -> Element {
    let face = source.map(|source| {
        image(source)
            .fit(ImageFit::Cover)
            .radius(Corner::Item.radius())
            .fill()
    });
    container(
        container(face)
            .background(palette().surface_variant)
            .radius(Corner::Item)
            .clip_content()
            .size(Length::px(THUMB), Length::px(THUMB)),
    )
    .padding(Inset::all(Space::HAIR))
    .any()
}

fn failure(link: Option<String>) -> Element {
    column! {
        icon(MaterialSymbol::BROKEN_IMAGE)
            .extent(Length::px(FAILED_GLYPH))
            .color(palette().text_muted);
        text(tr!("lightbox.failed")).label();
        if let Some(link) = link {
            button(text(tr!("lightbox.open-in-browser")))
                .secondary()
                .on_press(move || {
                    open_link(&link);
                    skip_view();
                });
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .any()
}

fn gutter(many: bool) -> f32 {
    match many {
        true => Space::NORMAL.px() + CHIP + Space::SNUG.px(),
        false => Space::NORMAL.px(),
    }
}
