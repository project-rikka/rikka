---
title: 冲突的服务
description: 与 Rikka 冲突的服务和设置。
---

## PulseAudio

Rikka 使用 PipeWire，它在 NixOS 中与 PulseAudio 冲突。请删除以下行：

```nix del={1}
services.pulseaudio.enable = true;
```

## TLP 和 auto-cpufreq

只有在两者都未启用时，Rikka 才会启用 `power-profiles-daemon`。如果其中任何一个正在运行，
则无法在 Rikka 中切换电源模式。

## 自动登录与其他显示管理器

`rikka.autologin.user` 不通过显示管理器启动 Rikka，因此同时启用显示管理器会导致构建失败。
请只使用其中一种，参阅[安装的第 4 步](/zh-cn/installation/existing-nixos/#4-启用-rikka-并选择启动方式)。
