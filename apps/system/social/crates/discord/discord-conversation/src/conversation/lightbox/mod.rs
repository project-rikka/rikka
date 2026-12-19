use std::sync::Arc;

use discord_hub::chat::Chat;
use discord_hub::conversation::lightbox::{Album, LOADED_AT};
use discord_hub::conversation::time;
use discord_hub::conversation::{Media, Overlay};
use discord_parts::pictures;
use discord_parts::widgets::context_row;
use rikka_app::prelude::*;
use rikka_ui::{Element, Handler};
use social_lightbox::lightbox;

use crate::conversation::media::notice_bar;

const PREVIEW_AT: f32 = 400.0;
const THUMB_AT: f32 = 52.0;
const FACE: f32 = 36.0;

pub fn framed(album: &Album, url: &str, face: Container) -> Element {
    let gallery = album.opened_at(url);
    let pressable = face
        .focusless()
        .on_press(move |overlay: &mut Overlay| overlay.open_gallery(gallery.clone()));
    let Some(shot) = album.shot(url).cloned() else {
        return pressable.any();
    };
    context_row(
        Handler::new(move |overlay: &mut Overlay, _: Modifiers| {
            overlay.set_menu_picture(shot.clone())
        }),
        pressable,
    )
}

pub fn view(chat: &Chat) -> Element {
    let conversation = chat.conversation();
    let Some(gallery) = conversation.overlay().gallery() else {
        return Element::empty();
    };
    let shot = gallery.shot();
    let sender = &gallery.album.sender;
    let preview = shot
        .preview
        .as_ref()
        .filter(|preview| **preview != shot.full)
        .and_then(|preview| pictures::fetched(preview, PREVIEW_AT));
    let picture =
        social_lightbox::Picture::new(shot.full.url(), pictures::fetching(&shot.full, LOADED_AT))
            .preview(preview)
            .stated(shot.width, shot.height)
            .animated(shot.animated);
    let shots = Arc::clone(&gallery.album.shots);
    lightbox(picture)
        .album(gallery.at, shots.len())
        .thumbnails(move |at| {
            let shot = &shots[at];
            pictures::fetched(shot.preview.as_ref().unwrap_or(&shot.full), THUMB_AT)
                .map(ImageSource::from)
        })
        .header(
            pictures::face(sender.avatar.as_ref(), &sender.name, FACE),
            sender.name.clone(),
            time::sent_at(sender.at),
        )
        .caption(shot.description.clone())
        .link(shot.url.clone())
        .notice(conversation.media().notice().map(notice_bar))
        .on_show(|overlay: &mut Overlay, at: usize| overlay.show_shot(at))
        .on_save(shot.saving())
        .on_close(|overlay: &mut Overlay| overlay.close())
        .on_failure(Media::show_notice)
        .build()
}
