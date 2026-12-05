---
title: Removing Rikka
description: Take Rikka out of your NixOS configuration.
---

1. Delete `rikka.enable`, `rikka.autologin.user` and any other `rikka.*` options.
2. Remove `rikka.nixosModules.default` and `./rikka` from your modules.
3. Remove the `rikka` input. If `nixpkgs` follows `rikka/nixpkgs`, point it at a
   nixpkgs URL directly instead.
4. Delete the `rikka/` directory and rebuild.

If you started Rikka with `rikka.autologin.user`, the machine boots to a text
console afterwards; enable another desktop or display manager in the same rebuild
if you want a graphical login.
