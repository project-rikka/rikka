use std::path::PathBuf;

use cargo_rikka::store_paths;

#[test]
fn whole_store_paths_are_found_in_binaries() {
    let first = "/nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57";
    let second = "/nix/store/am3jllf15cgy32askchla514km3d5vf6-mold-unwrapped-3.0.0";
    let bytes = format!(
        "\0{first}/lib/ld-linux.so.2\0{second}/bin:{first}/lib\0/nix/store/short\0/nix/store/"
    );
    assert_eq!(
        store_paths(bytes.as_bytes()),
        [PathBuf::from(first), PathBuf::from(second)]
    );
}
