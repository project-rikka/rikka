---
title: Graphics drivers
description: Set up Intel, AMD and NVIDIA graphics for Rikka.
---

## Intel and AMD

No configuration is required. Rikka sets `hardware.graphics.enable` and uses its own
Mesa. See [Choosing nixpkgs](/configuration/nixpkgs/).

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

Rikka supports NVIDIA Turing (GTX 16xx / RTX 20xx) and newer GPUs.
