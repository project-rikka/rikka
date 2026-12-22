---
title: 选择应用
description: 安装 Rikka 的可选应用。
---

Rikka 模块始终会安装桌面和核心应用，其他应用均为可选。

## 列出可选应用

```sh
nix eval --json github:project-rikka/rikka#catalog
```

`offer` 不为 `required` 的条目是可选应用。

## 启用应用

对每个应用，使用以下任一方式：

- 在“软件包”应用的 **Rikka 应用**中选择。选择会保存到 `rikka/apps.nix`，然后重新构建系统。
- 在你自己的配置中启用：

  ```nix title="configuration.nix"
  rikka.apps.music.enable = true;
  ```

:::caution
请勿对同一个应用同时使用两种方式。两处定义的优先级相同，取值不同时 NixOS 会报告冲突。
:::
