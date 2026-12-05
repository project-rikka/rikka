---
title: 故障排除
description: 安装和使用 Rikka 时最常见的问题及其解决方法。
---

## 「设置」提示“Rikka does not manage this system's configuration”

`rikka.configuration.flake` 为 `null`，或者系统构建时没有包含 Rikka 模块。请设置该选项并重新构建，
参阅[位于 /etc/nixos 之外的配置](/zh-cn/docs/configuration/location/)。

## 「设置」提示目录“does not hold Rikka's modules”

`rikka.configuration.modules` 指定的目录中没有 `default.nix`。请在该目录中生成模块：

```sh
nix flake init -t github:project-rikka/rikka#modules
```

## 重新构建失败，提示“… is published only in Rikka's binary cache”

Nix 没有使用 `https://rikka.cachix.org`。请带上[安装第 5 步](/zh-cn/docs/installation/existing-nixos/#5-重新构建)
中的选项重新构建一次，之后 Rikka 模块会一直保持该缓存的设置。

不在 `nix.settings.trusted-users` 中的用户无法添加 substituter，因此请以 root 身份重新构建。

## 重新构建失败，提示“path '…/rikka/default.nix' does not exist”

文件确实存在，但未被 Git 跟踪，而 flake 会忽略未被跟踪的文件。请在 flake 中运行：

```sh
git add rikka
```

## 会话启动后又退回控制台

查看日志：

```sh
journalctl -b -u rikka-autologin   # 使用 rikka.autologin.user 时
journalctl -b --user               # 使用显示管理器时
```

常见原因是缺少 Vulkan 1.3 驱动，或显卡不支持 KMS，请参阅[系统要求](/zh-cn/docs/requirements/)和
[显卡驱动](/zh-cn/docs/hardware/graphics/)。
