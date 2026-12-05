---
title: Module options
description: Every option of the Rikka NixOS module, with its type, default and an example.
---

The NixOS module `rikka.nixosModules.default` declares these options.

## `rikka.enable`

Installs and enables the Rikka desktop.

- **Type:** boolean
- **Default:** `false`

## `rikka.apps.<id>.enable`

Installs the optional app `<id>`. There is one such option for every optional app
in Rikka's catalog; see [Choosing apps](/docs/configuration/apps/).

- **Type:** boolean
- **Default:** `false`
- **Example:** `rikka.apps.music.enable = true;`

## `rikka.autologin.user`

Starts Rikka on tty1 as this user at boot, without a login screen. It cannot be
combined with another display manager.

- **Type:** null or string
- **Default:** `null`
- **Example:** `"alice"`

## `rikka.terminal.prompt.enable`

Gives bash, zsh and fish in Rikka's Terminal the Rikka starship prompt. A personal
`~/.config/starship.toml` replaces the preset, and enabling `programs.starship`
hands the prompt to that module everywhere.

- **Type:** boolean
- **Default:** `true`
- **Example:** `false`

## `rikka.configuration.flake`

The flake this system is built from. Rikka's Settings, Packages and system updates
edit the modules in `rikka.configuration.modules` and rebuild this flake as root.
`null` turns those features off.

- **Type:** null or absolute path
- **Default:** `"/etc/nixos"`
- **Example:** `"/home/alice/nixos"`

## `rikka.configuration.modules`

The directory inside the flake holding the modules Rikka writes, which this
configuration imports. Running
`nix flake init -t github:project-rikka/rikka#modules` inside it creates them.

- **Type:** null or absolute path
- **Default:** `"<flake>/rikka"`, or `null` when `rikka.configuration.flake` is
  `null`
- **Example:** `"/home/alice/nixos/hosts/laptop/rikka"`
