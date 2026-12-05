---
title: 位于 /etc/nixos 之外的配置
description: 为 Rikka 指定其他位置的 flake、管理多台机器，或关闭配置编辑。
---

Rikka 的「设置」和「软件包」应用会编辑 `rikka/` 目录中的模块，并以 root 身份重新构建你的
flake。默认情况下，它们认为 flake 位于 `/etc/nixos`，模块位于 `/etc/nixos/rikka`。

## 指定 flake 的位置

```nix title="configuration.nix"
rikka.configuration = {
  flake = "/home/alice/nixos";
  modules = "/home/alice/nixos/hosts/laptop/rikka";
};
```

`modules` 默认为 `<flake>/rikka`，且必须位于 flake 内部。Rikka 写入的文件会沿用目录的所有者，
因此放在主目录下的配置仍归你所有。

## 一个 flake 管理多台机器

为每台机器准备单独的模块目录，并从该机器的配置中导入。在每个目录中运行以下命令生成模块：

```sh
nix flake init -t github:project-rikka/rikka#modules
```

与 `nixos-rebuild` 一样，Rikka 会重新构建与本机主机名同名的配置。如果 flake 中只有一个配置，
则无论名称如何都会使用它。

## 关闭配置编辑

如果想使用 Rikka 但不让它编辑你的配置：

```nix title="configuration.nix"
rikka.configuration.flake = null;
```

此时「设置」中的系统相关页面和「软件包」应用会显示 Rikka 未管理你的配置，并且不会修改任何文件。
这种情况下不需要 `rikka/` 目录。
