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

## `rikka.autologin.kiosk`

不启动桌面，而是在简易会话（只有壁纸和一个工作区，没有任务栏和锁屏）中只启动这个程序及其参数。
程序退出时会话也随之结束。需要设置 `rikka.autologin.user`。RikkaOS 的 U 盘镜像就是这样运行安装程序的。

- **类型：** null 或非空字符串列表
- **默认值：** `null`
- **示例：** `[ "rikka-terminal" ]`

## `rikka.fetch.enable`

安装 fastfetch，它会显示 RikkaOS 和 Rikka 的图像。个人的
`~/.config/fastfetch/config.jsonc` 会取代系统的配置。

- **类型：** 布尔值
- **默认值：** `true`
- **示例：** `false`

此模块还会将系统命名为 RikkaOS（`/etc/os-release` 和启动菜单中的 `system.nixos.distroName`
与 `distroId`）；如需更改，请设置这些选项。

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
