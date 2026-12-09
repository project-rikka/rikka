---
title: Rikka が書き込むオプション
description: Rikka の「設定」アプリと「パッケージ」アプリが代わりに書き込む NixOS のオプション。
---

「設定」アプリと「パッケージ」アプリは、次のオプションを `rikka/` 内のモジュールに書き込みます。

:::caution
Rikka で変更する前に、自分の設定にある同じオプションの定義を削除します。2 つの定義は
同じ優先度のため、NixOS が競合として報告します。
:::

| Rikka での場所         | オプション                                                                                                                                                                                                  |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ユーザー               | `users.users.<you>.description`                                                                                                                                                                             |
| システム               | `networking.hostName`、`boot.loader.systemd-boot.configurationLimit`、`nix.gc.*`、`nix.optimise.automatic`、`nix.settings.experimental-features`、`nixpkgs.config.allowUnfree`                              |
| 日付と時刻             | `time.timeZone`、`time.hardwareClockInLocalTime`、`services.automatic-timezoned.enable`、`services.timesyncd.enable`、`networking.timeServers`                                                              |
| 言語と地域、キーボード | `i18n.defaultLocale`、`i18n.extraLocaleSettings.LC_MESSAGES`、`services.xserver.xkb.layout`、`services.xserver.xkb.variant`、`console.useXkbConfig`、`console.earlySetup`、`i18n.inputMethod.fcitx5.addons` |
| 電源とバッテリー       | `services.logind.settings.Login.*`、`services.upower.*`                                                                                                                                                     |
| リモートデスクトップ   | `security.pam.services.rikka-remote`、ファイアウォールの UDP ポート                                                                                                                                         |
| パッケージ             | `environment.systemPackages`、インストールした `programs.*` と `services.*`、`rikka.apps.*`                                                                                                                 |

`environment.systemPackages` のようなリストは自分の定義とマージされるため、競合しません。
