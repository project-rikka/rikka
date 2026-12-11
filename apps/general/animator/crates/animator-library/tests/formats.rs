use std::path::Path;

use animator_library::Format;

#[test]
fn media_files_classify_as_videos_and_pictures_that_are_not_listed() {
    let cases = [
        ("dance.MP4", Some("video"), false),
        ("clip.webm", Some("video"), false),
        ("poster.png", Some("image"), false),
        ("photo.JPG", Some("image"), false),
        ("song.wav", Some("sound"), true),
        ("miku.pmx", Some("model"), true),
        ("notes.txt", None, false),
    ];
    for (name, kind, listed) in cases {
        let format = Format::from_path(Path::new(name));
        let found = format.map(|format| match format {
            Format::Video(_) => "video",
            Format::Image(_) => "image",
            Format::Sound(_) => "sound",
            format if format.is_model() => "model",
            _ => "other",
        });
        assert_eq!(found, kind, "{name}");
        assert_eq!(format.is_some_and(Format::is_listed), listed, "{name}");
    }
}
