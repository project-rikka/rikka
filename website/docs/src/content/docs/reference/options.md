---
title: Module options
description: Options of the Rikka NixOS module.
---

The NixOS module `rikka.nixosModules.default` provides these options.

## `rikka.enable`

Installs and enables the Rikka desktop.

- **Type:** boolean
- **Default:** `false`

## `rikka.apps.<id>.enable`

Installs the optional app `<id>`. See [Choosing apps](/configuration/apps/) for the
list of apps.

- **Type:** boolean
- **Default:** `false`
- **Example:** `rikka.apps.music.enable = true;`

## `rikka.autologin.user`

Starts Rikka on tty1 as this user at boot, without a login screen. Cannot be used with
another display manager.

- **Type:** null or string
- **Default:** `null`
- **Example:** `"alice"`

## `rikka.autologin.kiosk`

Starts only this program, with its arguments, instead of the desktop. The session has
one workspace and no taskbar or lock screen, and ends when the program exits. Requires
`rikka.autologin.user`.

- **Type:** null or non-empty list of strings
- **Default:** `null`
- **Example:** `[ "rikka-terminal" ]`

## `rikka.fetch.enable`

Installs fastfetch with a RikkaOS configuration. `~/.config/fastfetch/config.jsonc`
takes precedence.

- **Type:** boolean
- **Default:** `true`
- **Example:** `false`

The module also sets the system name to RikkaOS in `/etc/os-release` and the boot menu.
To change it, set `system.nixos.distroName` and `system.nixos.distroId`.

## `rikka.configuration.flake`

The flake this system is built from. Rikka's Settings and Packages apps and system
updates edit the modules in `rikka.configuration.modules` and rebuild this flake as
root. Set to `null` to turn off these features.

- **Type:** null or absolute path
- **Default:** `"/etc/nixos"`
- **Example:** `"/home/alice/nixos"`

## `rikka.configuration.modules`

The directory in the flake for the modules Rikka writes. Your configuration must import
it. To create the modules, run `nix flake init -t github:project-rikka/rikka#modules`
in the directory.

- **Type:** null or absolute path
- **Default:** `"<flake>/rikka"`, or `null` when `rikka.configuration.flake` is
  `null`
- **Example:** `"/home/alice/nixos/hosts/laptop/rikka"`
