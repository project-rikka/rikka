---
title: 動作要件
description: Rikka に必要なハードウェアと NixOS の設定。
---

## マシン

x86_64 マシン。

## グラフィックス

Vulkan 1.3 とカーネルモードセッティング（KMS）に対応した GPU が必要です。

- Intel
- AMD
- NVIDIA Turing（GTX 16xx / RTX 20xx）以降

NVIDIA ではオープンカーネルモジュールが必要です。詳しくは、
[グラフィックスドライバー](/ja/hardware/graphics/)を参照してください。

:::caution[仮想マシン]
ほとんどの仮想マシンでは、仮想 GPU が必要な機能に対応していないため、Rikka は動作しません。
:::

## NixOS

NixOS unstable（推奨）または最新の安定版。詳しくは、
[nixpkgs の選び方](/ja/configuration/nixpkgs/)を参照してください。

## flake ベースの設定

Rikka には flake が必要です。チャンネルを使用している場合は、
[既存の NixOS に Rikka を追加](/ja/installation/existing-nixos/#1-flake-を使う)の手順で flake に
移行してください。
