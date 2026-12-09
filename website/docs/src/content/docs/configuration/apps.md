---
title: Choosing apps
description: Which apps Rikka always installs, and how to add the optional ones.
---

The Rikka module always installs the desktop and its core apps. Every other app is
optional.

## List the optional apps

```sh
nix eval --json github:project-rikka/rikka#catalog
```

Every entry whose `offer` is not `required` is optional.

## Enable an app

Choose one of these ways for each app:

- **In the Packages app**, under **Rikka apps**. It writes your choices to
  `rikka/apps.nix` and rebuilds.
- **In your own configuration**, for example:

  ```nix title="configuration.nix"
  rikka.apps.music.enable = true;
  ```

:::caution
Do not enable the same app both ways: both definitions have the same priority, so
NixOS reports a conflict when they differ.
:::
