---
title: 競合するサービス
description: Rikka と併用できないサービスや設定と、その対処。
---

## PulseAudio

Rikka は PipeWire を使い、NixOS は両方が有効だとビルドを拒否します。次の行を削除します。

```nix del={1}
services.pulseaudio.enable = true;
```

## TLP と auto-cpufreq

Rikka は、どちらも有効でない場合にのみ `power-profiles-daemon` を有効にします。
いずれかが動作している間は、Rikka の電源プロファイル操作は利用できません。

## 自動ログインとほかのディスプレイマネージャー

`rikka.autologin.user` はディスプレイマネージャーの代わりに Rikka を起動するため、
ほかのディスプレイマネージャーも有効だと NixOS がビルドを中止します。どちらか一方だけを
使います。[インストールの手順 4](/ja/docs/installation/existing-nixos/#4-rikka-を有効にして起動方法を選ぶ)
を参照します。
