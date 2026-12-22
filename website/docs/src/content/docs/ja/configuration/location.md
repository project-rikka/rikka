---
title: /etc/nixos 以外にある設定
description: flake の場所の指定、複数のマシンの管理、設定の編集の無効化。
---

「設定」アプリと「パッケージ」アプリは、`rikka/` ディレクトリ内のモジュールを編集し、
root 権限で flake をリビルドします。既定では、flake の場所は `/etc/nixos`、モジュールの
場所は `/etc/nixos/rikka` です。

## flake の場所を指定する

```nix title="configuration.nix"
rikka.configuration = {
  flake = "/home/alice/nixos";
  modules = "/home/alice/nixos/hosts/laptop/rikka";
};
```

`modules` の既定値は `<flake>/rikka` です。flake 内のディレクトリを指定してください。Rikka が
書き込むファイルの所有者は、ディレクトリの所有者と同じになります。

## 1 つの flake で複数のマシンを管理する

マシンごとにモジュール用のディレクトリを作成し、そのマシンの設定で import します。
各ディレクトリで次のコマンドを実行してください。

```sh
nix flake init -t github:project-rikka/rikka#modules
```

`nixos-rebuild` と同様に、マシンのホスト名と一致する構成がリビルドされます。flake 内の構成が
1 つだけの場合は、名前に関係なくその構成が使用されます。

## 設定の編集を無効にする

Rikka による設定の編集を無効にするには、次のように指定します。

```nix title="configuration.nix"
rikka.configuration.flake = null;
```

この場合、「設定」アプリのシステム関連のページと「パッケージ」アプリからシステムを変更できなく
なります。`rikka/` ディレクトリは不要です。
