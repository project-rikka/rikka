use launcher_install::JavaSupply;
use launcher_release::{Host, Requirement};

use crate::support::{host, runtime};

#[test]
fn hosts_meet_only_what_they_provide() {
    let runtime = runtime();
    let linux = host(runtime.path());
    let windows = Host {
        glibc: None,
        libraries: None,
        java: JavaSupply::Downloaded,
    };
    let glibc = |version: &str| Requirement::Glibc {
        version: version.to_owned(),
    };
    let library = |soname: &str| Requirement::Library {
        soname: soname.to_owned(),
    };
    let cases = [
        ("older glibc", &linux, glibc("2.43"), true),
        ("same glibc", &linux, glibc("2.44"), true),
        ("newer glibc", &linux, glibc("2.45"), false),
        ("glibc by number, not text", &linux, glibc("2.5"), true),
        ("no glibc", &windows, glibc("2.17"), false),
        (
            "bundled library",
            &linux,
            library("libpipewire-0.3.so.0"),
            true,
        ),
        ("missing library", &linux, library("libvulkan.so.1"), false),
        (
            "library outside the runtime",
            &linux,
            library("../libpipewire-0.3.so.0"),
            false,
        ),
        (
            "installed Java",
            &linux,
            Requirement::Java { major: 25 },
            true,
        ),
        ("newer Java", &linux, Requirement::Java { major: 26 }, false),
        (
            "downloaded Java",
            &windows,
            Requirement::Java { major: 99 },
            true,
        ),
        ("unknown requirement", &linux, Requirement::Unknown, false),
    ];
    for (case, host, requirement, met) in cases {
        assert_eq!(host.satisfies(&requirement), met, "{case}");
    }
}
