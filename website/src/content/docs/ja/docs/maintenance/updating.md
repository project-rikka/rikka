---
title: 更新
description: 「パッケージ」アプリまたはターミナルから、Rikka とシステム全体を更新します。
---

## 「パッケージ」アプリから

「パッケージ」アプリは、`nix flake update` と同様に flake 全体を更新してリビルドします。
進捗とログは通知と「システム更新」アプリに表示されます。

## ターミナルから

```sh
cd /etc/nixos
sudo nix flake update
sudo nixos-rebuild switch --flake /etc/nixos
```

Rikka だけを更新する場合は、`sudo nix flake update` の代わりに
`sudo nix flake update rikka` を実行します。

## project-rikka/packages からの移行

Rikka は以前 flake `github:project-rikka/packages` で配布していましたが、現在は
`github:project-rikka/rikka` へ転送するだけで、いずれ削除します。

1. `flake.nix` の input を変更します。

   ```nix title="flake.nix"
   rikka.url = "github:project-rikka/rikka";
   ```

2. `sudo nix flake update rikka` を実行します。
3. [インストールの手順 5](/ja/docs/installation/existing-nixos/#5-リビルド)
   のバイナリキャッシュのオプションを付けて、一度リビルドします。
