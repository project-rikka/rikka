---
title: トラブルシューティング
description: Rikka のインストールや利用でよく起きる問題と、その解決方法。
---

## 「設定」アプリに「Rikka does not manage this system's configuration」と表示される

`rikka.configuration.flake` が `null` になっているか、Rikka のモジュールを含めずに
システムがビルドされています。オプションを設定してリビルドします。
[/etc/nixos 以外にある設定](/ja/docs/configuration/location/)を参照します。

## 「設定」アプリに、ディレクトリが「does not hold Rikka's modules」と表示される

`rikka.configuration.modules` で指定したディレクトリに `default.nix` がありません。
そのディレクトリ内でモジュールを作成します。

```sh
nix flake init -t github:project-rikka/rikka#modules
```

## リビルドが「… is published only in Rikka's binary cache」で失敗する

Nix が `https://rikka.cachix.org` を使っていません。
[インストールの手順 5](/ja/docs/installation/existing-nixos/#5-リビルド) のオプションを
付けて一度リビルドすると、以降は Rikka のモジュールがキャッシュの設定を維持します。

`nix.settings.trusted-users` に含まれないユーザーは substituter を追加できないため、
root としてリビルドします。

## リビルドが「path '…/rikka/default.nix' does not exist」で失敗する

ファイルは存在しますが、Git が追跡しておらず、flake は追跡されていないファイルを無視します。
flake 内で次のコマンドを実行します。

```sh
git add rikka
```

## セッションが起動してすぐコンソールに戻る

ログを確認します。

```sh
journalctl -b -u rikka-autologin   # rikka.autologin.user を使っている場合
journalctl -b --user               # ディスプレイマネージャーを使っている場合
```

多くの場合、Vulkan 1.3 ドライバの不足か、GPU が KMS に対応していないことが原因です。
[動作要件](/ja/docs/requirements/)と[グラフィックドライバ](/ja/docs/hardware/graphics/)を
参照します。
