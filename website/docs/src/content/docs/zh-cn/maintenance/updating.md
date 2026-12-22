---
title: 更新
description: 更新 Rikka 和整个系统。
---

## 在“软件包”应用中

“软件包”应用会更新整个 flake 并重新构建系统。可以在通知或“系统更新”应用中查看进度和日志。

## 在终端中

```sh
cd /etc/nixos
sudo nix flake update
sudo nixos-rebuild switch --flake /etc/nixos
```

如果只更新 Rikka，请用 `sudo nix flake update rikka` 代替 `sudo nix flake update`。
