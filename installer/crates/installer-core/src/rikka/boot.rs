use rikka_nix_edit::{Expr, Set};

use crate::{
    answers::Answers,
    error::Result,
    layout::{BOOT_MOUNT, EFI_MOUNT},
};

pub const KERNEL_PACKAGES: &str = "linuxPackages_latest";

pub(crate) fn body(answers: &Answers) -> Result<Set> {
    let set = Set::new()
        .bind("boot.loader.systemd-boot.enable", true)
        .bind("boot.loader.systemd-boot.configurationLimit", 10);
    let set = match answers.storage.layout()?.splits_boot() {
        true => set
            .bind("boot.loader.systemd-boot.xbootldrMountPoint", BOOT_MOUNT)
            .bind("boot.loader.efi.efiSysMountPoint", EFI_MOUNT),
        false => set,
    };
    Ok(set.bind("boot.loader.efi.canTouchEfiVariables", true).bind(
        "boot.kernelPackages",
        Expr::reference(["pkgs", KERNEL_PACKAGES])?,
    ))
}
