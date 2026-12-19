use discord_core::Picture;
use discord_hub::pictures;
use rikka_app::prelude::*;

pub use pictures::{fetched, fetching};

pub fn face(picture: Option<&Picture>, name: &str, side: f32) -> Avatar {
    avatar(name.to_owned()).extent(side).picture(
        picture
            .and_then(|picture| fetched(picture, side))
            .map(ImageSource::from),
    )
}
