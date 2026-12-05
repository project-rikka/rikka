---
title: 冲突的服务
description: 无法与 Rikka 同时使用的服务和设置，以及应对方法。
---

## PulseAudio

Rikka 使用 PipeWire，两者同时启用时 NixOS 会拒绝构建。请删除：

```nix del={1}
services.pulseaudio.enable = true;
```

## TLP 和 auto-cpufreq

只有在两者都未启用时，Rikka 才会启用 `power-profiles-daemon`。其中任何一个在运行期间，
Rikka 的电源模式控制都不可用。

## 自动登录与其他显示管理器

`rikka.autologin.user` 会代替显示管理器启动 Rikka，因此同时启用其他显示管理器时，NixOS
会中止构建。两者只能选其一，请参阅[安装的第 4 步](/zh-cn/docs/installation/existing-nixos/#4-启用-rikka-并选择启动方式)。
