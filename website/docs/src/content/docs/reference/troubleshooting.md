---
title: Troubleshooting
description: Fixes for common problems with Rikka.
---

## Settings says “Rikka does not manage this system's configuration”

`rikka.configuration.flake` is `null`, or the system was built without the Rikka
module. Set the option and rebuild. See
[Configurations outside /etc/nixos](/configuration/location/).

## Settings says the directory “does not hold Rikka's modules”

The directory in `rikka.configuration.modules` has no `default.nix`. Run this command in
the directory to create the modules:

```sh
nix flake init -t github:project-rikka/rikka#modules
```

## The rebuild fails with “… is published only in Rikka's binary cache”

Nix is not using `https://rikka.cachix.org`. Rebuild as root with the options from
[step 5 of the installation](/installation/existing-nixos/#5-rebuild). Later rebuilds do
not need them.

## The rebuild fails with “path '…/rikka/default.nix' does not exist”

Git does not track the files, and flakes ignore untracked files. Run this command in the
flake:

```sh
git add rikka
```

## The session starts and falls back to the console

Check the logs:

```sh
journalctl -b -u rikka-autologin   # with rikka.autologin.user
journalctl -b --user               # with a display manager
```

Common causes are a missing Vulkan 1.3 driver and a GPU without KMS support. See
[Requirements](/requirements/) and [Graphics drivers](/hardware/graphics/).
