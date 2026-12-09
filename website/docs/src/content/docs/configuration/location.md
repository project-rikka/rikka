---
title: Configurations outside /etc/nixos
description: Point Rikka at a flake elsewhere, manage several machines, or turn configuration editing off.
---

Rikka's Settings and Packages apps edit the modules in your `rikka/` directory and
rebuild your flake as root. By default they expect the flake in `/etc/nixos` and the
modules in `/etc/nixos/rikka`.

## Point Rikka at your flake

```nix title="configuration.nix"
rikka.configuration = {
  flake = "/home/alice/nixos";
  modules = "/home/alice/nixos/hosts/laptop/rikka";
};
```

`modules` defaults to `<flake>/rikka` and must live inside the flake. Files Rikka
writes keep the directory's owner, so a configuration in your home directory stays
yours.

## Several machines in one flake

Give each machine its own modules directory and import it from that machine's
configuration. Create the modules inside each directory with:

```sh
nix flake init -t github:project-rikka/rikka#modules
```

Rikka rebuilds the configuration named after the machine's hostname, just like
`nixos-rebuild`. A flake with a single configuration is used whatever its name.

## Turn configuration editing off

To use Rikka without it editing your configuration:

```nix title="configuration.nix"
rikka.configuration.flake = null;
```

The system pages in Settings and the Packages app then show that Rikka does not
manage your configuration, and change no files. You need no `rikka/` directory in
that case.
