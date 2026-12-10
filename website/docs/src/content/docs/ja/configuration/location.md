---
title: /etc/nixos 以外にある設定
description: 別の場所にある flake を Rikka に指定する、複数のマシンを管理する、設定の編集を無効にする。
---

Rikka の「設定」アプリと「パッケージ」アプリは、`rikka/` ディレクトリ内のモジュールを編集し、
root 権限で flake をリビルドします。既定では flake が `/etc/nixos`、モジュールが
`/etc/nixos/rikka` にあるものとして動作します。

## flake の場所を指定する

```nix title="configuration.nix"
rikka.configuration = {
  flake = "/home/alice/nixos";
  modules = "/home/alice/nixos/hosts/laptop/rikka";
};
```

`modules` の既定値は `<flake>/rikka` で、flake の中にある必要があります。Rikka が
書き込むファイルの所有者はディレクトリの所有者と同じになるため、ホームディレクトリに
置いた設定も自分の所有のままです。

## 1 つの flake で複数のマシンを管理する

マシンごとにモジュール用のディレクトリを用意し、そのマシンの設定から import します。
各ディレクトリの中で次のコマンドを実行してモジュールを作成します。

```sh
nix flake init -t github:project-rikka/rikka#modules
```

Rikka は `nixos-rebuild` と同様、マシンのホスト名と同じ名前の構成をリビルドします。
flake 内の構成が 1 つだけの場合は、名前に関係なくその構成を使います。

## 設定の編集を無効にする

設定を Rikka に編集させずに使うには、次のようにします。

```nix title="configuration.nix"
rikka.configuration.flake = null;
```

「設定」アプリのシステム関連ページと「パッケージ」アプリは、Rikka が設定を管理していない
と表示し、ファイルを変更しません。この場合 `rikka/` ディレクトリは不要です。
