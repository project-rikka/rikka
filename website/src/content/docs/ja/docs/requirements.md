---
title: 動作要件
description: Rikka に必要なハードウェアと NixOS の構成。
---

## マシン

x86_64 マシン。

## グラフィックス

Vulkan 1.3 とカーネルモードセッティング (KMS) ドライバに対応した GPU:

- Intel
- AMD
- NVIDIA Turing (GTX 16xx / RTX 20xx) 以降

NVIDIA ではオープンカーネルモジュールが必要です。
[グラフィックドライバ](/ja/docs/hardware/graphics/)を参照します。

:::caution[仮想マシン]
ほとんどの仮想マシンでは、仮想 GPU がコンポジターの要件を満たせないため、
デスクトップが動作しません。
:::

## NixOS

NixOS unstable（推奨）または最新の安定版。それぞれと Rikka の関係は
[nixpkgs の選び方](/ja/docs/configuration/nixpkgs/)を参照します。

## flake ベースの設定

Rikka は flake を通じてインストールします。まだ channels を使っている場合は、
[既存の NixOS に Rikka を追加](/ja/docs/installation/existing-nixos/#1-flake-を使う)
の手順で flake に移行できます。
