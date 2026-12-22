---
title: Conflicting services
description: Services and settings that conflict with Rikka.
---

## PulseAudio

Rikka uses PipeWire, which conflicts with PulseAudio in NixOS. Remove this line:

```nix del={1}
services.pulseaudio.enable = true;
```

## TLP and auto-cpufreq

Rikka enables `power-profiles-daemon` only when neither service is enabled. If either
is running, power profiles are not available in Rikka.

## Another display manager with automatic login

`rikka.autologin.user` starts Rikka without a display manager, so the build fails if a
display manager is also enabled. Use only one of them. See
[step 4 of the installation](/installation/existing-nixos/#4-enable-rikka-and-choose-how-it-starts).
