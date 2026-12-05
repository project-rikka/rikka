---
title: 显卡驱动
description: 为 Rikka 配置 Intel、AMD 和 NVIDIA 显卡。
---

## Intel 和 AMD

使用 NixOS 的默认设置即可开箱即用。Rikka 会自动启用 `hardware.graphics.enable`，并使用自带的
Mesa 进行绘制，请参阅[选择 nixpkgs](/zh-cn/docs/configuration/nixpkgs/)。

## NVIDIA

请使用开源内核模块并启用模式设置：

```nix title="configuration.nix"
services.xserver.videoDrivers = [ "nvidia" ];
hardware.nvidia = {
  open = true;
  modesetting.enable = true;
  package = config.boot.kernelPackages.nvidiaPackages.latest;
};
nixpkgs.config.allowUnfree = true;
```

支持 Turing 架构（GTX 16 系列 / RTX 20 系列）及更新的 NVIDIA 显卡。
