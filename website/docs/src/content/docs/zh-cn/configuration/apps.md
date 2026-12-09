---
title: 选择应用
description: Rikka 始终安装哪些应用，以及如何添加可选应用。
---

Rikka 模块始终会安装桌面及其核心应用，其他应用均为可选。

## 列出可选应用

```sh
nix eval --json github:project-rikka/rikka#catalog
```

凡是 `offer` 不为 `required` 的条目都是可选应用。

## 启用应用

对每个应用，从以下方式中任选其一：

- **在「软件包」应用中**的 **Rikka 应用**里勾选。你的选择会写入 `rikka/apps.nix` 并重新构建。
- **在你自己的配置中**启用，例如：

  ```nix title="configuration.nix"
  rikka.apps.music.enable = true;
  ```

:::caution
同一个应用不要同时用两种方式启用：两处定义优先级相同，取值不同时 NixOS 会报告冲突。
:::
