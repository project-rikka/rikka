use rikka_nix_edit::Document;
use rikka_test_property::Property;

const MODULE: &str = "{ config, pkgs, ... }:\n{\n  # kept\n  networking.hostName = \"rikka\";\n  \
    environment.systemPackages = with pkgs; [ git (vim.override { x = 1; }) ];\n  \
    services.openssh = { enable = true; ports = [ 22 ]; };\n  text = ''\n    a ${b}\n  '';\n}\n";

#[test]
fn a_damaged_module_that_opens_is_kept_as_written() {
    Property::new().cases(2048).check(
        |source| source.damage(MODULE.as_bytes()).into_text(),
        |text| {
            if let Ok(document) = Document::parse(text.clone()) {
                assert_eq!(document.to_string(), text);
            }
        },
    );
}

#[test]
fn deeply_nested_modules_are_read_or_refused() {
    for depth in [100, 390, 1000, 20_000] {
        for text in [
            "[".repeat(depth) + &"]".repeat(depth),
            "(".repeat(depth) + "1" + &")".repeat(depth),
            "{ a = ".repeat(depth) + "1" + &"; }".repeat(depth),
            "x: ".repeat(depth) + "x",
            "with a; ".repeat(depth) + "b",
            "let a = 1; in ".repeat(depth) + "a",
            "if a then b else ".repeat(depth) + "c",
            "!".repeat(depth) + "true",
            "1 + ".repeat(depth) + "1",
        ] {
            let read = Document::parse(text.as_str());
            assert_eq!(read.is_ok(), depth < 400, "{depth} of {:?}", &text[..8]);
        }
    }
}
