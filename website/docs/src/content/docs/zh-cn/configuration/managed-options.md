---
title: Rikka 代为写入的选项
description: Rikka 的「设置」和「软件包」应用代你写入的 NixOS 选项。
---

「设置」和「软件包」应用会把以下选项写入 `rikka/` 中的模块。

:::caution
在 Rikka 中修改某个选项之前，请先删除你自己配置中对该选项的定义。两处定义优先级相同，
NixOS 会报告定义冲突。
:::

| Rikka 中的位置   | 选项                                                                                                                                                                                                        |
| ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 用户             | `users.users.<you>.description`                                                                                                                                                                             |
| 系统             | `networking.hostName`、`boot.loader.systemd-boot.configurationLimit`、`nix.gc.*`、`nix.optimise.automatic`、`nix.settings.experimental-features`、`nixpkgs.config.allowUnfree`                              |
| 日期和时间       | `time.timeZone`、`time.hardwareClockInLocalTime`、`services.automatic-timezoned.enable`、`services.timesyncd.enable`、`networking.timeServers`                                                              |
| 语言与地区、键盘 | `i18n.defaultLocale`、`i18n.extraLocaleSettings.LC_MESSAGES`、`services.xserver.xkb.layout`、`services.xserver.xkb.variant`、`console.useXkbConfig`、`console.earlySetup`、`i18n.inputMethod.fcitx5.addons` |
| 电源和电池       | `services.logind.settings.Login.*`、`services.upower.*`                                                                                                                                                     |
| 远程桌面         | `security.pam.services.rikka-remote`、防火墙 UDP 端口                                                                                                                                                       |
| 软件包           | `environment.systemPackages`、你安装的 `programs.*` 和 `services.*`、`rikka.apps.*`                                                                                                                         |

`environment.systemPackages` 这类列表会与你自己的定义合并，因此不会冲突。
