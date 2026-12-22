---
title: Choosing apps
description: Install Rikka's optional apps.
---

The Rikka module always installs the desktop and its core apps. All other apps are
optional.

## List the optional apps

```sh
nix eval --json github:project-rikka/rikka#catalog
```

Entries whose `offer` is not `required` are optional.

## Enable an app

Use one of these methods for each app:

- Select it in the **Packages** app under **Rikka apps**. The app saves your choice in
  `rikka/apps.nix` and rebuilds the system.
- Enable it in your own configuration:

  ```nix title="configuration.nix"
  rikka.apps.music.enable = true;
  ```

:::caution
Do not use both methods for the same app. The definitions have the same priority, so
NixOS reports a conflict if they differ.
:::
