---
title: Removing Rikka
description: Remove Rikka from your NixOS configuration.
---

1. Delete `rikka.enable`, `rikka.autologin.user` and any other `rikka.*` options.
2. Remove `rikka.nixosModules.default` and `./rikka` from your modules.
3. Remove the `rikka` input. If `nixpkgs` follows `rikka/nixpkgs`, set a nixpkgs URL
   instead.
4. Delete the `rikka/` directory and rebuild.

If you used `rikka.autologin.user`, the machine will boot to a text console. For a
graphical login, enable another desktop or display manager in the same rebuild.
