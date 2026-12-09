---
title: Options Rikka writes
description: The NixOS options Rikka's Settings and Packages apps write for you.
---

The Settings and Packages apps write these options into the modules in `rikka/`.

:::caution
Remove your own definition of an option before changing it in Rikka. Both
definitions have the same priority, so NixOS reports them as conflicting.
:::

| Where in Rikka              | Options                                                                                                                                                                                                     |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Users                       | `users.users.<you>.description`                                                                                                                                                                             |
| System                      | `networking.hostName`, `boot.loader.systemd-boot.configurationLimit`, `nix.gc.*`, `nix.optimise.automatic`, `nix.settings.experimental-features`, `nixpkgs.config.allowUnfree`                              |
| Date & time                 | `time.timeZone`, `time.hardwareClockInLocalTime`, `services.automatic-timezoned.enable`, `services.timesyncd.enable`, `networking.timeServers`                                                              |
| Language & region, Keyboard | `i18n.defaultLocale`, `i18n.extraLocaleSettings.LC_MESSAGES`, `services.xserver.xkb.layout`, `services.xserver.xkb.variant`, `console.useXkbConfig`, `console.earlySetup`, `i18n.inputMethod.fcitx5.addons` |
| Power & battery             | `services.logind.settings.Login.*`, `services.upower.*`                                                                                                                                                     |
| Remote desktop              | `security.pam.services.rikka-remote`, firewall UDP ports                                                                                                                                                    |
| Packages                    | `environment.systemPackages`, the `programs.*` and `services.*` you install, `rikka.apps.*`                                                                                                                 |

Lists such as `environment.systemPackages` merge with your own, so they never
conflict.
