use rikka_nix::Channel;

#[test]
fn flake_reports_nixpkgs_input() {
    for (inputs, expected) in [
        (
            r#"nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";"#,
            Some(Channel::Release("26.05".to_owned())),
        ),
        (
            r#"nixpkgs.follows = "rikka/nixpkgs";"#,
            Some(Channel::Unstable),
        ),
        (r#"nixpkgs.follows = "other/nixpkgs";"#, None),
    ] {
        let flake = format!(
            r#"
{{
  inputs = {{
    rikka.url = "github:project-rikka/rikka";
    {inputs}
  }};

  outputs = inputs@{{ nixpkgs, rikka, ... }}: {{ }};
}}
"#
        );
        assert_eq!(Channel::from_flake(&flake), expected, "{inputs}");
    }
}
