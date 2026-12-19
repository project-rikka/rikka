use twitter_core::{Avatar, PictureSize, sized_picture};

#[test]
fn avatar_urls_pick_the_nearest_variant() {
    let avatar = Avatar::new("https://pbs.twimg.com/profile_images/1/abc_normal.jpg");
    assert_eq!(
        avatar.url_for(40),
        "https://pbs.twimg.com/profile_images/1/abc_normal.jpg"
    );
    assert_eq!(
        avatar.url_for(96),
        "https://pbs.twimg.com/profile_images/1/abc_200x200.jpg"
    );
    assert_eq!(
        avatar.url_for(1000),
        "https://pbs.twimg.com/profile_images/1/abc.jpg"
    );
}

#[test]
fn media_pictures_carry_format_and_size() {
    assert_eq!(
        sized_picture("https://pbs.twimg.com/media/Gabc.jpeg", PictureSize::Small),
        "https://pbs.twimg.com/media/Gabc?format=jpg&name=small"
    );
    assert_eq!(
        sized_picture(
            "https://pbs.twimg.com/media/Gabc.png?format=png&name=orig",
            PictureSize::Large
        ),
        "https://pbs.twimg.com/media/Gabc?format=png&name=large"
    );
}
