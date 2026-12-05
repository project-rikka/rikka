---
title: Graphics drivers
description: Set up Intel, AMD and NVIDIA graphics for Rikka.
---

## Intel and AMD

These GPUs work out of the box with NixOS defaults. Rikka enables
`hardware.graphics.enable` for you and draws with its own Mesa; see
[Choosing nixpkgs](/docs/configuration/nixpkgs/).

## NVIDIA

Use the open kernel modules with modesetting:

```nix title="configuration.nix"
services.xserver.videoDrivers = [ "nvidia" ];
hardware.nvidia = {
  open = true;
  modesetting.enable = true;
  package = config.boot.kernelPackages.nvidiaPackages.latest;
};
nixpkgs.config.allowUnfree = true;
```

NVIDIA cards from the Turing generation (GTX 16xx / RTX 20xx) onwards are
supported.
