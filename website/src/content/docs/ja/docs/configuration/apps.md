---
title: アプリの選び方
description: Rikka が常にインストールするアプリと、オプションのアプリを追加する方法。
---

Rikka のモジュールは、デスクトップとコアアプリを常にインストールします。それ以外の
アプリはすべてオプションです。

## オプションのアプリを一覧する

```sh
nix eval --json github:project-rikka/rikka#catalog
```

`offer` が `required` 以外の項目がオプションのアプリです。

## アプリを有効にする

アプリごとに、次のどちらかの方法を選びます。

- **「パッケージ」アプリ**の **Rikka のアプリ** から選択します。選択内容が `rikka/apps.nix` に
  書き込まれ、リビルドされます。
- **自分の設定**に記述します。例:

  ```nix title="configuration.nix"
  rikka.apps.music.enable = true;
  ```

:::caution
同じアプリを両方の方法で有効にしません。2 つの定義は同じ優先度のため、値が異なると
NixOS が競合として報告します。
:::
