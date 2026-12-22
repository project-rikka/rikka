---
title: 模块选项
description: Rikka NixOS 模块的选项。
---

NixOS 模块 `rikka.nixosModules.default` 提供以下选项。

## `rikka.enable`

安装并启用 Rikka 桌面。

- **类型：** 布尔值
- **默认值：** `false`

## `rikka.apps.<id>.enable`

安装可选应用 `<id>`。应用列表请参阅[选择应用](/zh-cn/configuration/apps/)。

- **类型：** 布尔值
- **默认值：** `false`
- **示例：** `rikka.apps.music.enable = true;`

## `rikka.autologin.user`

开机时跳过登录界面，以该用户身份在 tty1 上启动 Rikka。不能与其他显示管理器同时使用。

- **类型：** null 或字符串
- **默认值：** `null`
- **示例：** `"alice"`

## `rikka.autologin.kiosk`

不启动桌面，只启动指定的程序及其参数。会话只有一个工作区，没有任务栏和锁屏，并在程序退出时结束。
需要设置 `rikka.autologin.user`。

- **类型：** null 或非空字符串列表
- **默认值：** `null`
- **示例：** `[ "rikka-terminal" ]`

## `rikka.fetch.enable`

安装带有 RikkaOS 配置的 fastfetch。如果存在 `~/.config/fastfetch/config.jsonc`，则优先使用。

- **类型：** 布尔值
- **默认值：** `true`
- **示例：** `false`

此模块还会将 `/etc/os-release` 和启动菜单中的系统名称设为 RikkaOS。如需更改，请设置
`system.nixos.distroName` 和 `system.nixos.distroId`。

## `rikka.configuration.flake`

用于构建系统的 flake。“设置”“软件包”应用和系统更新会编辑 `rikka.configuration.modules`
中的模块，并以 root 身份重新构建该 flake。设为 `null` 可关闭这些功能。

- **类型：** null 或绝对路径
- **默认值：** `"/etc/nixos"`
- **示例：** `"/home/alice/nixos"`

## `rikka.configuration.modules`

flake 中存放 Rikka 所写模块的目录，需要在你的配置中导入。要创建模块，请在该目录中运行
`nix flake init -t github:project-rikka/rikka#modules`。

- **类型：** null 或绝对路径
- **默认值：** `"<flake>/rikka"`，当 `rikka.configuration.flake` 为 `null` 时为 `null`
- **示例：** `"/home/alice/nixos/hosts/laptop/rikka"`
