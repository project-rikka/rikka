---
title: Updating
description: Update Rikka and the rest of your system, from the Packages app or a terminal.
---

## From the Packages app

The Packages app updates your whole flake, as `nix flake update` does, and
rebuilds. Progress and logs appear in a notification and in the Updates app.

## From a terminal

```sh
cd /etc/nixos
sudo nix flake update
sudo nixos-rebuild switch --flake /etc/nixos
```

To update only Rikka, run `sudo nix flake update rikka` instead of
`sudo nix flake update`.

## Moving from project-rikka/packages

Rikka used to be published as the flake `github:project-rikka/packages`, which now
only forwards to `github:project-rikka/rikka` and will be removed.

1. In `flake.nix`, change the input:

   ```nix title="flake.nix"
   rikka.url = "github:project-rikka/rikka";
   ```

2. Run `sudo nix flake update rikka`.
3. Rebuild once with the binary cache options from
   [step 5 of the installation](/docs/installation/existing-nixos/#5-rebuild).
