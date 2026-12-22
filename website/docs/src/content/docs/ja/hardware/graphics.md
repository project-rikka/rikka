---
title: グラフィックスドライバー
description: Intel、AMD、NVIDIA の GPU の設定。
---

## Intel と AMD

設定は不要です。`hardware.graphics.enable` は自動で有効になり、Mesa は Rikka のものが使用
されます。詳しくは、[nixpkgs の選び方](/ja/configuration/nixpkgs/)を参照してください。

## NVIDIA

オープンカーネルモジュールとモードセッティングを有効にします。

```nix title="configuration.nix"
services.xserver.videoDrivers = [ "nvidia" ];
hardware.nvidia = {
  open = true;
  modesetting.enable = true;
  package = config.boot.kernelPackages.nvidiaPackages.latest;
};
nixpkgs.config.allowUnfree = true;
```

Turing 世代（GTX 16xx / RTX 20xx）以降の GPU に対応しています。
