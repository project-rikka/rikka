use pixiv_account::Family;
use rikka_dirs::Paths;
use rikka_i18n::I18nBuilder;
use social_surface::{Opener, Surface, Translations};

pub(crate) fn open(
    paths: &Paths,
    opener: &Opener,
    translations: &Translations,
) -> Result<Vec<Box<dyn Surface>>, Box<dyn std::error::Error>> {
    let state = paths.state_dir();
    let cache = paths.cache_dir();
    let pixiv = Family::open(state)?;
    Ok(vec![
        Box::new(discord_surface::open(
            state,
            cache,
            opener.clone(),
            translations.clone(),
        )?),
        Box::new(twitter_surface::open(
            state,
            opener.clone(),
            translations.clone(),
        )?),
        Box::new(youtube_surface::open(
            state,
            opener.clone(),
            translations.clone(),
        )?),
        Box::new(pixiv_surface::open(state, pixiv.clone(), opener.clone())),
        Box::new(fanbox_surface::open(pixiv, opener.clone())),
        Box::new(bilibili_surface::open(
            state,
            opener.clone(),
            translations.clone(),
        )?),
    ])
}

pub(crate) fn catalogs(builder: I18nBuilder) -> I18nBuilder {
    let builder = discord_surface::catalogs()
        .into_iter()
        .fold(builder, I18nBuilder::embedded);
    builder
        .embedded(rikka_translators::CATALOGS)
        .embedded(social_surface::CATALOGS)
        .embedded(social_lightbox::CATALOGS)
        .embedded(twitter_surface::CATALOGS)
        .embedded(youtube_surface::CATALOGS)
        .embedded(pixiv_surface::CATALOGS)
        .embedded(fanbox_surface::CATALOGS)
        .embedded(bilibili_surface::CATALOGS)
}
