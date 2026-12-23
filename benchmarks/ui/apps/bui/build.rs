use std::path::Path;

fn main() {
    bench_native::bui(Path::new(
        "../../../../crates/foundation/rikka-wayland-protocols/xml/protocols",
    ));
}
