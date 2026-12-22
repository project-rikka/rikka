---
title: Rikka の削除
description: NixOS の設定から Rikka を削除します。
---

1. `rikka.enable`、`rikka.autologin.user` など、`rikka.*` のオプションをすべて削除します。
2. `rikka.nixosModules.default` と `./rikka` を `modules` から削除します。
3. input の `rikka` を削除します。`nixpkgs` で `rikka/nixpkgs` を `follows` に指定している
   場合は、代わりに nixpkgs の URL を指定します。
4. `rikka/` ディレクトリを削除してリビルドします。

`rikka.autologin.user` を使用していた場合、削除後はテキストコンソールが起動します。
グラフィカルなログイン画面が必要な場合は、同じリビルドでほかのデスクトップやディスプレイ
マネージャーを有効にしてください。
