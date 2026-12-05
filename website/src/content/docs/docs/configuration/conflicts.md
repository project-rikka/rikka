---
title: Conflicting services
description: Services and settings that do not work alongside Rikka, and what to do about them.
---

## PulseAudio

Rikka uses PipeWire, and NixOS refuses to build with both. Remove:

```nix del={1}
services.pulseaudio.enable = true;
```

## TLP and auto-cpufreq

Rikka enables `power-profiles-daemon` only when neither is active. While either
runs, Rikka's power profile controls stay unavailable.

## Another display manager with automatic login

`rikka.autologin.user` starts Rikka in place of a display manager, so NixOS aborts
the build when another one is enabled too. Use one or the other; see
[step 4 of the installation](/docs/installation/existing-nixos/#4-enable-rikka-and-choose-how-it-starts).
