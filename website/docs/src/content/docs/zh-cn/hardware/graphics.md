---
title: 显卡驱动
description: 为 Rikka 配置 Intel、AMD 和 NVIDIA 显卡。
---

## Intel 和 AMD

这些显卡在 NixOS 默认设置下即可直接使用。Rikka 会自动启用 `hardware.graphics.enable`，并用自带的
Mesa 绘制，请参阅[选择 nixpkgs](/zh-cn/configuration/nixpkgs/)。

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
