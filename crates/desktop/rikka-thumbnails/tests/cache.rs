use std::path::Path;

use rikka_thumbnails::{Cache, Size};

const URI: &str = "file:///tmp/a%20b.png";

#[test]
fn thumbnail_path_follows_spec() {
    let cache = Cache::at("/cache/thumbnails");

    assert_eq!(
        cache.path_of(URI, Size::Normal),
        Path::new("/cache/thumbnails/normal/f2584ab78dd95a88bd0d3f0ecaee7a8c.png")
    );
    assert!(
        cache
            .path_of(URI, Size::XxLarge)
            .starts_with("/cache/thumbnails/xx-large")
    );
    assert!(
        cache
            .failure_path(URI, "rikka-files")
            .starts_with("/cache/thumbnails/fail/rikka-files")
    );
}
