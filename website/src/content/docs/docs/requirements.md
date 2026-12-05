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

NVIDIA cards need the open kernel modules; see
[Graphics drivers](/docs/hardware/graphics/).

:::caution[Virtual machines]
Most virtual machines cannot run the desktop, because their virtual GPUs lack the
features the compositor requires.
:::

## NixOS

NixOS unstable (recommended) or the latest stable release. See
[Choosing nixpkgs](/docs/configuration/nixpkgs/) for how each works with Rikka.

## A flake-based configuration

Rikka is installed through flakes. If your system still uses channels, the guide to
[adding Rikka to an existing NixOS](/docs/installation/existing-nixos/#1-use-a-flake)
converts it for you.
