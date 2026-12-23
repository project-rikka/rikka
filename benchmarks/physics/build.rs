fn main() {
    println!("cargo::rerun-if-changed=native/engine.h");
    bench_native::box3d("native/box3d.c");
    bench_native::bullet("native/bullet.cpp");
    bench_native::jolt("native/jolt.cpp");
}
