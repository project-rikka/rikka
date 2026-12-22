---
title: 競合するサービス
description: Rikka と競合するサービスと設定。
---

## PulseAudio

Rikka は PipeWire を使用します。NixOS では PulseAudio と同時に有効にできないため、次の行を
削除してください。

```nix del={1}
services.pulseaudio.enable = true;
```

## TLP と auto-cpufreq

どちらも無効の場合にのみ、`power-profiles-daemon` が有効になります。いずれかを使用している
場合、Rikka で電源モードを切り替えることはできません。

## 自動ログインとほかのディスプレイマネージャー

`rikka.autologin.user` は、ディスプレイマネージャーを使わずに Rikka を起動します。
ディスプレイマネージャーと同時に有効にするとビルドに失敗するため、どちらか一方だけを使用して
ください。詳しくは、[インストールの手順 4](/ja/installation/existing-nixos/#4-rikka-を有効にして起動方法を選ぶ)
を参照してください。
