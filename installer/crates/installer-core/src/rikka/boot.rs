use rikka_nix_edit::{Expr, Set};

use crate::error::Result;

pub const KERNEL_PACKAGES: &str = "linuxPackages_latest";

pub(crate) fn body() -> Result<Set> {
    Ok(Set::new()
        .bind("boot.loader.systemd-boot.enable", true)
        .bind("boot.loader.systemd-boot.configurationLimit", 10)
        .bind("boot.loader.efi.canTouchEfiVariables", true)
        .bind(
            "boot.kernelPackages",
            Expr::reference(["pkgs", KERNEL_PACKAGES])?,
        ))
}
