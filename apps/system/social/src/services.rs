use rikka_i18n::I18nBuilder;
use social_surface::{Context, Provider, Surface};

static PROVIDERS: &[&Provider] = &[
    &discord_surface::PROVIDER,
    &twitter_surface::PROVIDER,
    &youtube_surface::PROVIDER,
    &pixiv_surface::PROVIDER,
    &fanbox_surface::PROVIDER,
    &bilibili_surface::PROVIDER,
];

pub(crate) fn open(context: &Context) -> Result<Vec<Box<dyn Surface>>, Box<dyn std::error::Error>> {
    PROVIDERS
        .iter()
        .map(|provider| (provider.open)(context))
        .collect()
}

pub(crate) fn catalogs(builder: I18nBuilder) -> I18nBuilder {
    [
        rikka_translators::CATALOGS,
        social_surface::CATALOGS,
        social_lightbox::CATALOGS,
    ]
    .into_iter()
    .chain(
        PROVIDERS
            .iter()
            .flat_map(|provider| provider.catalogs.iter().copied()),
    )
    .fold(builder, I18nBuilder::embedded)
}
