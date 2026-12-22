---
title: アプリの選び方
description: Rikka のオプションのアプリをインストールします。
---

デスクトップと基本のアプリは常にインストールされます。それ以外のアプリはオプションです。

## オプションのアプリを一覧する

```sh
nix eval --json github:project-rikka/rikka#catalog
```

`offer` が `required` 以外の項目がオプションのアプリです。

## アプリを有効にする

アプリごとに、次のどちらかの方法で有効にします。

- 「パッケージ」アプリの **Rikka のアプリ** で選択します。選択内容は `rikka/apps.nix` に
  保存され、システムがリビルドされます。
- 自分の設定で有効にします。

  ```nix title="configuration.nix"
  rikka.apps.music.enable = true;
  ```

:::caution
同じアプリに両方の方法を使わないでください。定義の優先度が同じため、値が異なると競合エラーに
なります。
:::
