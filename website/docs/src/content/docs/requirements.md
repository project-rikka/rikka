---
title: Requirements
description: The hardware and NixOS setup Rikka needs.
---

## Machine

An x86_64 machine.

## Graphics

A GPU with Vulkan 1.3 and a kernel modesetting (KMS) driver:

- Intel
- AMD
- NVIDIA Turing (GTX 16xx / RTX 20xx) or newer

NVIDIA cards need the open kernel modules. See
[Graphics drivers](/hardware/graphics/).

:::caution[Virtual machines]
Most virtual machines cannot run Rikka because their virtual GPUs lack required
features.
:::

## NixOS

NixOS unstable (recommended) or the latest stable release. See
[Choosing nixpkgs](/configuration/nixpkgs/).

## A flake-based configuration

Rikka requires flakes. If your system uses channels, see
[Add Rikka to an existing NixOS](/installation/existing-nixos/#1-use-a-flake) to
switch to a flake.
