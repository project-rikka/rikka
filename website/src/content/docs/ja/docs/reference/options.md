---
title: モジュールのオプション
description: Rikka の NixOS モジュールのすべてのオプションと、その型、既定値、例。
---

NixOS モジュール `rikka.nixosModules.default` は次のオプションを宣言します。

## `rikka.enable`

Rikka デスクトップをインストールして有効にします。

- **型:** 真偽値
- **既定値:** `false`

## `rikka.apps.<id>.enable`

オプションのアプリ `<id>` をインストールします。Rikka のカタログにあるオプションの
アプリごとに 1 つずつあります。[アプリの選び方](/ja/docs/configuration/apps/)を参照します。

- **型:** 真偽値
- **既定値:** `false`
- **例:** `rikka.apps.music.enable = true;`

## `rikka.autologin.user`

起動時にログイン画面を出さず、指定したユーザーで tty1 に Rikka を立ち上げます。
ほかのディスプレイマネージャーとは併用できません。

- **型:** null または文字列
- **既定値:** `null`
- **例:** `"alice"`

## `rikka.autologin.kiosk`

デスクトップの代わりに、シンプルなセッション (壁紙とワークスペース 1 つだけで、
タスクバーやロック画面はありません) でこのプログラムだけを引数付きで起動します。
プログラムが終了するとセッションも終わります。`rikka.autologin.user` が必要です。
RikkaOS の USB イメージはこの方法でインストーラーを動かしています。

- **型:** null または空でない文字列のリスト
- **既定値:** `null`
- **例:** `[ "rikka-terminal" ]`

## `rikka.fetch.enable`

RikkaOS と Rikka の絵を表示する fastfetch をインストールします。個人の
`~/.config/fastfetch/config.jsonc` があればシステムの設定の代わりにそれを使います。

- **型:** 真偽値
- **既定値:** `true`
- **例:** `false`

このモジュールはシステムの名前を RikkaOS にします (`/etc/os-release` と起動メニューの
`system.nixos.distroName` と `distroId`)。変えるにはそれらのオプションを設定します。

## `rikka.terminal.prompt.enable`

Rikka の Terminal で動く bash、zsh、fish に Rikka の starship プロンプトを使います。
個人の `~/.config/starship.toml` があればプリセットの代わりにそれを使い、
`programs.starship` を有効にするとプロンプトはどこでもそのモジュールに任されます。

- **型:** 真偽値
- **既定値:** `true`
- **例:** `false`

## `rikka.configuration.flake`

このシステムをビルドする flake。Rikka の設定アプリ、Packages アプリ、システムの更新は
`rikka.configuration.modules` 内のモジュールを編集し、この flake を root 権限で
リビルドします。`null` にするとこれらの機能を無効にします。

- **型:** null または絶対パス
- **既定値:** `"/etc/nixos"`
- **例:** `"/home/alice/nixos"`

## `rikka.configuration.modules`

Rikka が書き込むモジュールを置く flake 内のディレクトリで、この設定が import します。
その中で `nix flake init -t github:project-rikka/rikka#modules` を実行すると
モジュールが作成されます。

- **型:** null または絶対パス
- **既定値:** `"<flake>/rikka"`。`rikka.configuration.flake` が `null` なら `null`
- **例:** `"/home/alice/nixos/hosts/laptop/rikka"`
