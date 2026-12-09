---
title: Rikka の削除
description: NixOS の設定から Rikka を取り除きます。
---

1. `rikka.enable`、`rikka.autologin.user` など、`rikka.*` のオプションをすべて削除します。
2. `rikka.nixosModules.default` と `./rikka` を `modules` から除きます。
3. input `rikka` を削除します。`nixpkgs` が `rikka/nixpkgs` に追従している場合は、
   代わりに nixpkgs の URL を直接指定します。
4. `rikka/` ディレクトリを削除してリビルドします。

`rikka.autologin.user` で Rikka を起動していた場合、削除後はテキストコンソールで
起動します。グラフィカルなログインが必要なら、同じリビルドでほかのデスクトップや
ディスプレイマネージャーを有効にします。
