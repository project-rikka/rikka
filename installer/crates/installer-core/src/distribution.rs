pub const RIKKA_FLAKE: &str = "github:project-rikka/rikka";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BinaryCache {
    pub substituter: &'static str,
    pub public_key: &'static str,
}

pub const BINARY_CACHE: BinaryCache = BinaryCache {
    substituter: "https://rikka.cachix.org",
    public_key: "rikka.cachix.org-1:2xcLHbndKr7Wgm8QhuEwRiZ6mmsfVmbPF0j+dpM22ys=",
};

impl BinaryCache {
    #[must_use]
    pub fn nix_options(&self) -> [&'static str; 6] {
        [
            "--option",
            "extra-substituters",
            self.substituter,
            "--option",
            "extra-trusted-public-keys",
            self.public_key,
        ]
    }
}
