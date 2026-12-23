use cargo_rikka::Directives;

#[test]
fn both_spellings_are_read() {
    let found = Directives::parse(
        "cargo:rustc-link-lib=static=zstd\n\
         cargo::rustc-link-search=native=/out\n\
         cargo:rustc-flags=-l dylib=m -L/lib\n\
         cargo::rustc-cfg=fast\n\
         cargo::rustc-check-cfg=cfg(fast)\n\
         cargo:rustc-env=NAME=a=b\n\
         cargo:include=/headers\n\
         cargo::metadata=root=/root\n\
         cargo:rerun-if-changed=build.rs\n\
         cargo::rustc-link-arg-bins=resource.o\n\
         an ordinary line\n",
    )
    .expect("every directive is known");
    assert_eq!(found.libraries, ["static=zstd", "dylib=m"]);
    assert_eq!(found.searches, ["native=/out", "/lib"]);
    assert_eq!(found.cfgs, ["fast"]);
    assert_eq!(found.check_cfgs, ["cfg(fast)"]);
    assert_eq!(found.environment, [("NAME".to_owned(), "a=b".to_owned())]);
    assert_eq!(
        found.metadata,
        [
            ("include".to_owned(), "/headers".to_owned()),
            ("root".to_owned(), "/root".to_owned())
        ]
    );
    assert_eq!(found.link_arguments, ["resource.o"]);
}

#[test]
fn reported_errors_and_unknown_directives_are_refused() {
    for output in [
        "cargo::error=no compiler",
        "cargo::unheard-of=1",
        "cargo::novalue",
    ] {
        assert!(Directives::parse(output).is_err(), "{output}");
    }
}
