---
title: 位于 /etc/nixos 之外的配置
description: 指定 flake 的位置、管理多台机器，或关闭配置编辑。
---

Rikka 的“设置”和“软件包”应用会编辑 `rikka/` 目录中的模块，并以 root 身份重新构建你的
flake。默认情况下，flake 位于 `/etc/nixos`，模块位于 `/etc/nixos/rikka`。

## 指定 flake 的位置

```nix title="configuration.nix"
rikka.configuration = {
  flake = "/home/alice/nixos";
  modules = "/home/alice/nixos/hosts/laptop/rikka";
};
```

`modules` 默认为 `<flake>/rikka`，且必须位于 flake 内部。Rikka 写入的文件与该目录的所有者相同。

## 一个 flake 管理多台机器

为每台机器创建单独的模块目录，并在该机器的配置中导入。在每个目录中运行：

```sh
nix flake init -t github:project-rikka/rikka#modules
```

与 `nixos-rebuild` 一样，Rikka 会重新构建与主机名同名的配置。如果 flake 中只有一个配置，
则无论名称如何都会使用该配置。

## 关闭配置编辑

要禁止 Rikka 编辑你的配置：

```nix title="configuration.nix"
rikka.configuration.flake = null;
```

此时，“设置”中的系统相关页面和“软件包”应用将无法更改系统，也不需要 `rikka/` 目录。
