---
title: トラブルシューティング
description: Rikka のよくある問題と解決方法。
---

## 「設定」アプリに「Rikka does not manage this system's configuration」と表示される

`rikka.configuration.flake` が `null` か、Rikka のモジュールなしでシステムがビルドされています。
オプションを設定してリビルドしてください。詳しくは、
[/etc/nixos 以外にある設定](/ja/configuration/location/)を参照してください。

## 「設定」アプリに、ディレクトリが「does not hold Rikka's modules」と表示される

`rikka.configuration.modules` で指定したディレクトリに `default.nix` がありません。
そのディレクトリで次のコマンドを実行し、モジュールを作成してください。

```sh
nix flake init -t github:project-rikka/rikka#modules
```

## リビルドが「… is published only in Rikka's binary cache」で失敗する

Nix が `https://rikka.cachix.org` を使用していません。
[インストールの手順 5](/ja/installation/existing-nixos/#5-リビルド) のオプションを付けて、
root でリビルドしてください。次回以降、オプションは不要です。

## リビルドが「path '…/rikka/default.nix' does not exist」で失敗する

ファイルが Git で追跡されていません。追跡されていないファイルは flake で無視されます。
flake のディレクトリで次のコマンドを実行してください。

```sh
git add rikka
```

## セッションが起動してすぐコンソールに戻る

ログを確認してください。

```sh
journalctl -b -u rikka-autologin   # rikka.autologin.user を使っている場合
journalctl -b --user               # ディスプレイマネージャーを使っている場合
```

主な原因は、Vulkan 1.3 ドライバーがないことや、GPU が KMS に対応していないことです。
[動作要件](/ja/requirements/)と[グラフィックスドライバー](/ja/hardware/graphics/)を
参照してください。
