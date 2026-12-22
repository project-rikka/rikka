---
title: 更新
description: Rikka とシステム全体を更新します。
---

## 「パッケージ」アプリから

「パッケージ」アプリで更新すると、flake 全体が更新され、システムがリビルドされます。進行状況と
ログは、通知または「システム更新」アプリで確認できます。

## ターミナルから

```sh
cd /etc/nixos
sudo nix flake update
sudo nixos-rebuild switch --flake /etc/nixos
```

Rikka だけを更新する場合は、`sudo nix flake update` の代わりに
`sudo nix flake update rikka` を実行します。
