---
title: 卸载 Rikka
description: 从 NixOS 配置中移除 Rikka。
---

1. 删除 `rikka.enable`、`rikka.autologin.user` 以及其他所有 `rikka.*` 选项。
2. 从 `modules` 中移除 `rikka.nixosModules.default` 和 `./rikka`。
3. 移除 `rikka` input。如果 `nixpkgs` 跟随的是 `rikka/nixpkgs`，请改为直接指定 nixpkgs 的 URL。
4. 删除 `rikka/` 目录，然后重新构建。

如果你通过 `rikka.autologin.user` 启动 Rikka，卸载后计算机会启动到文本控制台；如需图形登录，
请在同一次重新构建中启用其他桌面或显示管理器。
