---
title: Troubleshooting
description: Fixes for the problems people most often meet when installing and running Rikka.
---

## Settings says “Rikka does not manage this system's configuration”

`rikka.configuration.flake` is `null`, or the system was built without the Rikka
module. Set the option and rebuild; see
[Configurations outside /etc/nixos](/docs/configuration/location/).

## Settings says the directory “does not hold Rikka's modules”

The directory in `rikka.configuration.modules` has no `default.nix`. Create the
modules inside it:

```sh
nix flake init -t github:project-rikka/rikka#modules
```

## The rebuild fails with “… is published only in Rikka's binary cache”

Nix is not using `https://rikka.cachix.org`. Rebuild once with the options from
[step 5 of the installation](/docs/installation/existing-nixos/#5-rebuild); the
Rikka module keeps the cache configured from then on.

A user who is not in `nix.settings.trusted-users` cannot add substituters, so run
the rebuild as root.

## The rebuild fails with “path '…/rikka/default.nix' does not exist”

The files exist, but Git does not track them, and flakes ignore untracked files.
In the flake, run:

```sh
git add rikka
```

## The session starts and falls back to the console

Read the logs:

```sh
journalctl -b -u rikka-autologin   # with rikka.autologin.user
journalctl -b --user               # with a display manager
```

The usual cause is a missing Vulkan 1.3 driver or a GPU without KMS; see
[Requirements](/docs/requirements/) and [Graphics drivers](/docs/hardware/graphics/).
