---
title: モジュールのオプション
description: Rikka の NixOS モジュールのオプション。
---

NixOS モジュール `rikka.nixosModules.default` のオプションです。

## `rikka.enable`

Rikka デスクトップをインストールして有効にします。

- **型:** 真偽値
- **既定値:** `false`

## `rikka.apps.<id>.enable`

オプションのアプリ `<id>` をインストールします。アプリの一覧は、
[アプリの選び方](/ja/configuration/apps/)を参照してください。

- **型:** 真偽値
- **既定値:** `false`
- **例:** `rikka.apps.music.enable = true;`

## `rikka.autologin.user`

ログイン画面を表示せず、指定したユーザーで tty1 に Rikka を起動します。ほかの
ディスプレイマネージャーとは併用できません。

- **型:** null または文字列
- **既定値:** `null`
- **例:** `"alice"`

## `rikka.autologin.kiosk`

デスクトップの代わりに、指定したプログラムと引数だけを起動します。セッションの
ワークスペースは 1 つで、タスクバーとロック画面はありません。プログラムを終了すると
セッションも終了します。`rikka.autologin.user` が必要です。

- **型:** null または空でない文字列のリスト
- **既定値:** `null`
- **例:** `[ "rikka-terminal" ]`

## `rikka.fetch.enable`

RikkaOS 用に設定した fastfetch をインストールします。`~/.config/fastfetch/config.jsonc` が
ある場合は、そちらが優先されます。

- **型:** 真偽値
- **既定値:** `true`
- **例:** `false`

`/etc/os-release` と起動メニューのシステム名も RikkaOS に変更されます。別の名前にするには、
`system.nixos.distroName` と `system.nixos.distroId` を設定してください。

## `rikka.configuration.flake`

システムのビルドに使用する flake です。「設定」アプリ、「パッケージ」アプリ、システムの更新では、
`rikka.configuration.modules` 内のモジュールが編集され、この flake が root 権限でリビルド
されます。`null` を指定すると、これらの機能が無効になります。

- **型:** null または絶対パス
- **既定値:** `"/etc/nixos"`
- **例:** `"/home/alice/nixos"`

## `rikka.configuration.modules`

Rikka が書き込むモジュールを保存する、flake 内のディレクトリです。設定から import してください。
モジュールを作成するには、このディレクトリで
`nix flake init -t github:project-rikka/rikka#modules` を実行します。

- **型:** null または絶対パス
- **既定値:** `"<flake>/rikka"`。`rikka.configuration.flake` が `null` なら `null`
- **例:** `"/home/alice/nixos/hosts/laptop/rikka"`
