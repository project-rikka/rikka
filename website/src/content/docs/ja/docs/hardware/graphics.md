---
title: グラフィックドライバ
description: Rikka のために Intel、AMD、NVIDIA のグラフィックスを設定します。
---

## Intel と AMD

NixOS の既定設定のまま動作します。Rikka が `hardware.graphics.enable` を自動で有効にし、
自前の Mesa で描画します。[nixpkgs の選び方](/ja/docs/configuration/nixpkgs/)を参照します。

## NVIDIA

オープンカーネルモジュールとモードセッティングを使います。

```nix title="configuration.nix"
services.xserver.videoDrivers = [ "nvidia" ];
hardware.nvidia = {
  open = true;
  modesetting.enable = true;
  package = config.boot.kernelPackages.nvidiaPackages.latest;
};
nixpkgs.config.allowUnfree = true;
```

Turing 世代 (GTX 16xx / RTX 20xx) 以降の NVIDIA カードに対応しています。
