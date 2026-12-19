use std::sync::Arc;

use fanbox_api::{Address, Article, Image, Piece};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_lightbox::Picture;

use crate::actions::Saving;
use crate::hub::{Bond, Fanbox, Stage};
use crate::{brand, pages, pictures, rail, signing};

const BODY: &str = "fanbox-desk";
const FACE: f32 = 36.0;

pub(crate) fn body() -> (&'static str, social_kit::ViewId) {
    (BODY, Fanbox::here_id())
}

pub(crate) fn framed() -> Element {
    container(component(|fanbox: &Fanbox| fanbox, view))
        .on_chord(Key::Escape, Modifiers::NONE, Fanbox::back)
        .on_chord(Key::ArrowLeft, Modifiers::ALT, Fanbox::back)
        .on_chord(Key::F(5), Modifiers::NONE, Fanbox::refresh_top)
        .on_chord(Key::Char('r'), Modifiers::CONTROL, Fanbox::refresh_top)
        .fill()
        .any()
}

fn view(fanbox: &Fanbox) -> Element {
    let (rank, name, page) = match fanbox.stage() {
        Stage::SignIn => (
            0,
            "sign-in",
            component(|fanbox: &Fanbox| fanbox, signing::view).any(),
        ),
        Stage::Connect => (
            1,
            "connect",
            component(|fanbox: &Fanbox| fanbox, signing::connect).any(),
        ),
        Stage::Checking => (
            2,
            "checking",
            component(|fanbox: &Fanbox| fanbox, checking).any(),
        ),
        Stage::Desk => (3, "desk", component(|fanbox: &Fanbox| fanbox, desk).any()),
    };
    page_stack(rank, page.fill())
        .named(name)
        .fill()
        .background(palette().background)
        .any()
}

fn checking(fanbox: &Fanbox) -> Element {
    let name = fanbox
        .current_key()
        .map(|key| fanbox.account_name(key))
        .unwrap_or_default();
    container(
        column! {
            icon(brand::mark()).extent(Length::px(40.0)).color(brand::accent());
            spinner();
            text(tr!("fanbox.connecting", name = name.as_str())).heading().semibold();
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center),
    )
    .center()
    .fill()
    .any()
}

fn desk(_: &Fanbox) -> Element {
    let columns = row! {
        component(|fanbox: &Fanbox| fanbox, rail::view).fill_height();
        rule_upright();
        component(|fanbox: &Fanbox| fanbox, center).grow(1.0).fill_height();
    }
    .fill();
    column_of([
        columns.build().keyed(body()),
        component(|fanbox: &Fanbox| fanbox, overlays).any(),
    ])
    .fill()
    .any()
}

fn toast_banner(fanbox: &Fanbox) -> Option<Element> {
    fanbox.here().toast.as_ref().map(|toast| {
        banner(toast.message.clone())
            .symbol(MaterialSymbol::INFO)
            .tint(brand::accent())
            .on_dismiss(tr!("fanbox.dismiss"), Fanbox::dismiss_toast)
            .fill_width()
            .any()
    })
}

fn center(fanbox: &Fanbox) -> Element {
    column! {
        collapsible(toast_banner(fanbox)).fill_width();
        component(|fanbox: &Fanbox| fanbox, pages::view).grow(1.0).fill_width();
    }
    .fill()
    .any()
}

fn overlays(fanbox: &Fanbox) -> Element {
    let mut layers: Vec<Element> = Vec::new();
    if fanbox.here().viewing.is_some() {
        layers.push(
            component(|fanbox: &Fanbox| fanbox, lightbox)
                .position(0.0, 0.0)
                .fill()
                .transition(fade())
                .anchored(Anchor::covering(body())),
        );
    }
    column_of(layers).any()
}

fn lightbox(fanbox: &Fanbox) -> Element {
    let Some(viewing) = fanbox.here().viewing.as_ref() else {
        return Element::empty();
    };
    let article = Arc::clone(&viewing.article);
    let count = images(&article).count();
    let index = viewing.index.min(count.saturating_sub(1));
    let Some(shown) = images(&article).nth(index) else {
        return Element::empty();
    };
    let client = fanbox.client();
    let picture = Picture::new(
        shown.original.clone(),
        pictures::fetching(client.clone(), &shown.original),
    )
    .preview(pictures::fetched(fanbox, &shown.thumbnail))
    .stated(shown.width, shown.height);
    let post = &article.post;
    let link = Address::Post {
        creator: Some(post.creator.clone()),
        id: post.id.clone(),
    }
    .url();
    let saving = Saving {
        url: shown.original.clone(),
        name: format!("{:03}.{}", index + 1, shown.extension),
    };
    let saved = Arc::clone(&article);
    let thumbnailed = Arc::clone(&article);
    social_lightbox::lightbox(picture)
        .album(index, count)
        .thumbnails(move |at| {
            let image = images(&thumbnailed).nth(at)?;
            pictures::fetching(client.clone(), &image.thumbnail)
                .ready()
                .cloned()
                .map(ImageSource::from)
        })
        .header(
            pictures::face(post.author.icon.as_deref(), &post.author.name, FACE),
            post.title.clone(),
            post.author.name.clone(),
        )
        .link(link)
        .notice(toast_banner(fanbox))
        .on_show(|fanbox: &mut Fanbox, at: usize| fanbox.show_image(at))
        .on_save(move |fanbox: &mut Fanbox| fanbox.save(Arc::clone(&saved), vec![saving.clone()]))
        .on_close(Fanbox::close_viewer)
        .on_failure(|fanbox: &mut Fanbox, message: String| fanbox.show_toast(message))
        .build()
}

fn images(article: &Article) -> impl Iterator<Item = &Image> {
    article.pieces.iter().filter_map(|piece| match piece {
        Piece::Image(image) => Some(image),
        _ => None,
    })
}

pub(crate) fn bond_failure(bond: &Bond) -> Option<String> {
    match bond {
        Bond::Failed(error) => Some(error.clone()),
        _ => None,
    }
}
