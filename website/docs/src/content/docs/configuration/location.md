---
title: Configurations outside /etc/nixos
description: Use a flake in another location, manage several machines, or turn off configuration editing.
---

Rikka's Settings and Packages apps edit the modules in your `rikka/` directory and
rebuild your flake as root. By default, the flake is in `/etc/nixos` and the modules
are in `/etc/nixos/rikka`.

## Set the flake location

```nix title="configuration.nix"
rikka.configuration = {
  flake = "/home/alice/nixos";
  modules = "/home/alice/nixos/hosts/laptop/rikka";
};
```

`modules` defaults to `<flake>/rikka` and must be inside the flake. Files written by
Rikka have the same owner as the directory.

## Several machines in one flake

Create a modules directory for each machine and import it in that machine's
configuration. In each directory, run:

```sh
nix flake init -t github:project-rikka/rikka#modules
```

Like `nixos-rebuild`, Rikka rebuilds the configuration that matches the machine's
hostname. If the flake has only one configuration, Rikka uses it regardless of its
name.

## Turn off configuration editing

To prevent Rikka from editing your configuration:

```nix title="configuration.nix"
rikka.configuration.flake = null;
```

The system pages in Settings and the Packages app then cannot change your system. You
do not need the `rikka/` directory.
