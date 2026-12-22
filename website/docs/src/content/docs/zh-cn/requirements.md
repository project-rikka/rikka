---
title: 系统要求
description: Rikka 所需的硬件和 NixOS 配置。
---

## 计算机

x86_64 架构的计算机。

## 显卡

支持 Vulkan 1.3 和内核模式设置（KMS）驱动的显卡：

- Intel
- AMD
- NVIDIA Turing 架构（GTX 16 系列 / RTX 20 系列）及更新的型号

NVIDIA 显卡需要使用开源内核模块，请参阅[显卡驱动](/zh-cn/hardware/graphics/)。

:::caution[虚拟机]
大多数虚拟机的虚拟显卡缺少所需的功能，因此无法运行 Rikka。
:::

## NixOS

NixOS unstable（推荐）或最新的稳定版。请参阅[选择 nixpkgs](/zh-cn/configuration/nixpkgs/)。

## 基于 flake 的配置

Rikka 需要使用 flake。如果你的系统仍在使用 channel，请按照
[在现有 NixOS 上添加 Rikka](/zh-cn/installation/existing-nixos/#1-使用-flake)
中的步骤迁移到 flake。
