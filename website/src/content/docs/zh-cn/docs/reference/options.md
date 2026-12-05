---
title: 模块选项
description: Rikka NixOS 模块的全部选项，以及它们的类型、默认值和示例。
---

NixOS 模块 `rikka.nixosModules.default` 声明了以下选项。

## `rikka.enable`

安装并启用 Rikka 桌面。

- **类型：** 布尔值
- **默认值：** `false`

## `rikka.apps.<id>.enable`

安装可选应用 `<id>`。Rikka 目录中的每个可选应用都有一个这样的选项，请参阅
[选择应用](/zh-cn/docs/configuration/apps/)。

- **类型：** 布尔值
- **默认值：** `false`
- **示例：** `rikka.apps.music.enable = true;`

## `rikka.autologin.user`

开机时跳过登录界面，以该用户身份在 tty1 上启动 Rikka。不能与其他显示管理器同时使用。

- **类型：** null 或字符串
- **默认值：** `null`
- **示例：** `"alice"`

## `rikka.terminal.prompt.enable`

为 Rikka 终端中的 bash、zsh 和 fish 启用 Rikka 的 starship 提示符。个人的
`~/.config/starship.toml` 会取代预设；启用 `programs.starship` 则在所有地方交由该模块接管提示符。

- **类型：** 布尔值
- **默认值：** `true`
- **示例：** `false`

## `rikka.configuration.flake`

构建本系统的 flake。Rikka 的「设置」「软件包」和系统更新会编辑 `rikka.configuration.modules`
中的模块，并以 root 身份重新构建该 flake。设为 `null` 则关闭这些功能。

- **类型：** null 或绝对路径
- **默认值：** `"/etc/nixos"`
- **示例：** `"/home/alice/nixos"`

## `rikka.configuration.modules`

flake 内存放 Rikka 所写模块的目录，由本配置导入。在其中运行
`nix flake init -t github:project-rikka/rikka#modules` 即可生成这些模块。

- **类型：** null 或绝对路径
- **默认值：** `"<flake>/rikka"`；当 `rikka.configuration.flake` 为 `null` 时为 `null`
- **示例：** `"/home/alice/nixos/hosts/laptop/rikka"`
