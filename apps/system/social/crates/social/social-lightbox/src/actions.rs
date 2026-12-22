use rikka_app::prelude::*;

#[derive(Clone, Debug, Default)]
pub struct PictureActions {
    pub copy: Option<Handler<()>>,
    pub save: Option<Handler<()>>,
    pub link: Option<String>,
}

impl PictureActions {
    #[must_use]
    pub fn menu(&self) -> Vec<MenuItem> {
        let mut items = Vec::new();
        if let Some(copy) = &self.copy {
            items.push(
                menu_item(tr!("lightbox.copy-image"))
                    .icon(MaterialSymbol::CONTENT_COPY)
                    .on_press(copy.clone()),
            );
        }
        if let Some(save) = &self.save {
            items.push(
                menu_item(tr!("lightbox.save-image"))
                    .icon(MaterialSymbol::DOWNLOAD)
                    .on_press(save.clone()),
            );
        }
        if let Some(link) = &self.link {
            if !items.is_empty() {
                items.push(menu_separator());
            }
            let copied = link.clone();
            let opened = link.clone();
            items.push(
                menu_item(tr!("lightbox.copy-link"))
                    .icon(MaterialSymbol::LINK)
                    .on_press(move || {
                        rikka_ui::clipboard::set_text(&copied);
                        skip_view();
                    }),
            );
            items.push(
                menu_item(tr!("lightbox.open-link"))
                    .icon(MaterialSymbol::OPEN_IN_NEW)
                    .on_press(move || {
                        open_link(&opened);
                        skip_view();
                    }),
            );
        }
        items
    }
}

pub(crate) fn open_link(url: &str) {
    if let Err(error) = rikka_open::open_link(url) {
        tracing::warn!("failed to open link: {error}");
    }
}
