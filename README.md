<h1 align="center">Rikka</h1>

<p align="center">
  A Linux desktop that also runs Windows and Android apps.<br>
  Built on NixOS, with its own Wayland compositor.
</p>

<p align="center">
  <a href="https://rikka.sh">Website</a> ·
  <a href="https://docs.rikka.sh/">Docs</a> ·
  <a href="https://github.com/project-rikka/rikka/releases/latest">Download</a> ·
  <a href="https://discord.gg/m39vzmyg5J">Discord</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/desktop-dark.webp">
  <img src=".github/assets/desktop-light.webp" alt="Rikka's Settings, the Android app Wikipedia and the Windows app Paint.NET side by side on one desktop.">
</picture>

<p align="center">
  <sub>Settings (Rikka), Wikipedia (Android) and Paint.NET (Windows) on one desktop.</sub>
</p>

> [!WARNING]
> Rikka is changing quickly. Updates can contain breaking changes.

## Windows apps

<img src=".github/assets/windows-apps.webp" alt="The Windows apps WPF Gallery and Paint.NET in windows of their own.">

Open an `.exe` or `.msi` file, and the app gets its own window on your desktop. Rikka does this without Wine or a virtual machine: it runs Microsoft's own Windows 11 system files on a Windows NT kernel rewritten in Rust.

- **Graphics:** Direct3D 9, 11 and 12, translated to Vulkan. OpenGL and Vulkan apps work too.
- **Games:** settings for DLSS, NVIDIA Reflex, HDR and a frame rate limit, for all apps or for each one.
- **Desktop integration:** installed apps and Steam games appear in the launcher.
- **Setup:** the first time you open a Windows app, Rikka downloads Windows and common runtimes from Microsoft.

Windows apps need Linux 6.14 or later. Many apps and games run, but not all of them do yet.

## Android apps

<img src=".github/assets/android-apps.webp" alt="The Android apps Calendar, Wikipedia and Mindustry in windows of their own.">

Open an `.apk` file to install it. Android apps get resizable windows, appear in the launcher and follow your light or dark theme. They run on Android 17 without an emulator or virtual machine.

- **ARM apps:** libraries built only for ARM64 phones are translated to run on your PC.
- **Google Play:** add the Play Store with one click, or use microG instead.
- **Video:** decoded on your graphics card.
- **Permissions:** apps ask before they use things like your files or microphone, and you can change your answer in Settings.

Apps that require a device certified by Google, such as some banking apps and games, do not work.

## Desktop

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="website/home/src/assets/desktop/windows.webp" alt="Files and Task Manager snapped side by side.">
      <p><b>Floating, tiling or scrolling</b><br>Snap floating windows, tile them automatically or line them up in scrolling columns.</p>
    </td>
    <td width="50%" valign="top">
      <img src="website/home/src/assets/desktop/overview.webp" alt="The overview with workspace thumbnails above the current workspace.">
      <p><b>Overview</b><br>See all workspaces and windows with a shortcut or a three-finger swipe.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="website/home/src/assets/desktop/launcher.webp" alt="The launcher listing Files, ADE, Task Manager, Packages and Proton.">
      <p><b>Launcher</b><br>Open apps, run commands, calculate, search the web and switch themes.</p>
    </td>
    <td width="50%" valign="top">
      <img src="website/home/src/assets/desktop/widgets.webp" alt="The widget editor with a wallpaper gallery and a widget list.">
      <p><b>Widgets</b><br>Calendar, weather, media, notes and system widgets, with a layout for each wallpaper.</p>
    </td>
  </tr>
</table>

<table>
  <tr>
    <td width="33%" align="center" valign="top">
      <img src="website/home/src/assets/desktop/clipboard.webp" alt="The clipboard history listing three copied screenshots." width="260">
      <p><b>Clipboard history</b><br>Search and pin what you copied. It is stored only in memory.</p>
    </td>
    <td width="33%" align="center" valign="top">
      <img src="website/home/src/assets/desktop/emoji.webp" alt="The emoji picker." width="260">
      <p><b>Emoji</b><br>Search in your language and insert into the focused app.</p>
    </td>
    <td width="33%" align="center" valign="top">
      <img src="website/home/src/assets/desktop/color-picker.webp" alt="The color picker's loupe above the picked value, edf4ff." width="200">
      <p><b>Color picker</b><br>Pick a color anywhere on screen and copy it in any format.</p>
    </td>
  </tr>
</table>

There is more built in:

- **Capture:** screenshots with markup, screen recording, and a scanner for QR codes and barcodes on your screen.
- **Instant replay:** save the last few minutes of your screen as a clip.
- **Remote desktop:** view and control another Rikka desktop.
- **Displays:** HDR, variable refresh rate, fractional scaling and night light.
- **Touch:** an on-screen keyboard and touchpad gestures.
- **Backup:** save your configuration and settings in one encrypted file.

## Themes

Choose from Catppuccin, Gruvbox, Nord, Tokyo Night, Rosé Pine and many more, create your own, or take Material You colors from your wallpaper. Every theme works with a solid, glass, liquid glass or frosted background.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="website/home/src/assets/desktop/themes/rikka-light.webp" alt="Files and Task Manager in Rikka Light.">
      <br><sub>Rikka Light</sub>
    </td>
    <td width="50%" align="center">
      <img src="website/home/src/assets/desktop/themes/gruvbox-light.webp" alt="Files and Task Manager in Gruvbox Light.">
      <br><sub>Gruvbox Light</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="website/home/src/assets/desktop/themes/ayu-dark.webp" alt="Files and Task Manager in Ayu Dark.">
      <br><sub>Ayu Dark</sub>
    </td>
    <td width="50%" align="center">
      <img src="website/home/src/assets/desktop/themes/nord.webp" alt="Files and Task Manager in Nord.">
      <br><sub>Nord</sub>
    </td>
  </tr>
</table>

## Apps

<img src=".github/assets/browser.webp" alt="Rikka's Browser with tabs in a sidebar, showing the Wikipedia article about snowflakes.">

Rikka comes with its own apps. You choose which of the optional ones to install.

| App | What it does |
|---|---|
| **Browser** | Chromium with tabs in a sidebar, spaces, split view, ad blocking and Chrome Web Store extensions |
| **Files** | Manage files and drives, open and create archives, convert pictures and videos |
| **ADE** | Work on projects with an AI agent that has its own browser and desktop |
| **Music** | Play local music, YouTube Music, Qobuz and SoundCloud in high resolution |
| **Social** | Discord, X, YouTube, Bilibili, pixiv and FANBOX in one place |
| **Proton** | Proton Mail, Drive, Pass and Authenticator |
| **Paint** | Edit pictures with layers, adjustments and effects |
| **Video Editor** | Edit videos on a timeline |
| **Animator** | Animate MMD, VRM and other 3D characters with music and camera work |
| **Viewer** | View pictures, videos, 3D models and text, and play audio |
| **Packages** | Search, install and remove software from Nixpkgs |

Terminal, Notepad, Calculator, Task Manager and Settings are included too.

## Installation

Rikka needs an x86_64 PC with a Vulkan 1.4 GPU from Intel, AMD or NVIDIA (GTX 16 series or newer). See the [requirements](https://docs.rikka.sh/requirements/).

- **New PC:** [install RikkaOS](https://docs.rikka.sh/installation/new-system/) from a USB drive.
- **Already on NixOS:** [add Rikka](https://docs.rikka.sh/installation/existing-nixos/) to your flake.

## License

[GPL-3.0](LICENSE). The Chromium engine comes from [rikka-chromium](https://github.com/project-rikka/rikka-chromium) under the BSD-3-Clause license.
