---
title: Updating
description: Update Rikka and the rest of your system.
---

## From the Packages app

The Packages app updates your entire flake and rebuilds the system. You can follow the
progress and logs in the notification or the System Updates app.

## From a terminal

```sh
cd /etc/nixos
sudo nix flake update
sudo nixos-rebuild switch --flake /etc/nixos
```

To update only Rikka, run `sudo nix flake update rikka` instead of
`sudo nix flake update`.
