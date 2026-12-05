# 安装 Rikka

Rikka 是一款面向 x86_64 架构 NixOS 的桌面环境。NixOS 模块通过 flake `github:project-rikka/rikka`
发布，其软件包预先构建并由二进制缓存 `https://rikka.cachix.org` 提供，因此只需将其构建进你的
NixOS 配置即可完成安装。

安装方式有两种：

- [全新安装 NixOS 和 Rikka](#全新安装-nixos-和-rikka)：
  由安装程序为你完成磁盘分区和全部初始配置。
- [在现有 NixOS 系统上添加 Rikka](#在现有-nixos-系统上添加-rikka)：
  保留现有配置，在此基础上加入 Rikka。

## 系统要求

- x86_64 架构的计算机。
- 支持 Vulkan 1.3 和内核模式设置（KMS）驱动的显卡：Intel、AMD，或 NVIDIA Turing
  架构（GTX 16 系列 / RTX 20 系列）及更新的型号。大多数虚拟机的虚拟显卡缺少合成器所需的功能，
  因此无法运行桌面。
- NixOS unstable（推荐）或最新的稳定版。
- 基于 flake 的配置。如果你仍在使用 channel，请参照下文第 1 步迁移到 flake。

## 全新安装 NixOS 和 Rikka

1. 以 UEFI 模式从 [NixOS Live USB](https://nixos.org/download/#nixos-iso) 启动计算机，
   并连接网络（Wi-Fi 可使用 `nmtui` 连接）。
2. 运行：

   ```sh
   curl -fsSL https://install.rikka.sh | sudo sh
   ```

3. 按照提示操作。安装程序可以清空你选择的磁盘，也可以让你手动分区并保留 Windows 等其他系统；
   在确认 Install 之前不会写入任何内容。随后生成 `/etc/nixos`，并安装集成了 Rikka 的 NixOS。
   安装完成后重启即可。

由于安装过程会写入磁盘，如果系统是从内置磁盘而非 Live 环境启动的，脚本会自动中止。
如果你已经装好了 NixOS，请改为按照下一节操作。

## 在现有 NixOS 系统上添加 Rikka

你的配置中需要包含以下内容：

1. flake input `rikka`。
2. NixOS 模块 `rikka.nixosModules.default`。
3. 由配置导入的 `rikka/` 目录。Rikka 的「设置」和「软件包」应用会把你的选择写入此目录。
4. `rikka.enable = true;`

以下步骤假定你的 flake 位于 `/etc/nixos`。如果在其他位置，请参阅
[位于 /etc/nixos 之外的配置](#位于-etcnixos-之外的配置)。

### 1. 使用 flake

如果 `/etc/nixos/flake.nix` 已存在，请跳过此步。

在未启用 flake 的系统上，第 5 步重新构建并启用 flake 之前，每条 `nix` 命令都需要加上
`--extra-experimental-features 'nix-command flakes'`。运行：

```sh
cd /etc/nixos
sudo nix --extra-experimental-features 'nix-command flakes' \
  flake init -t github:project-rikka/rikka
```

该命令会在 `configuration.nix` 所在目录下创建 `flake.nix` 和 `rikka/`，同时完成了第 2、3 步的内容，
因此可以直接跳到第 4 步。

生成的 `flake.nix` 会将 `./configuration.nix` 与 Rikka 一起构建，并以 `networking.hostName`
作为系统名称。它要求 `hardware-configuration.nix` 中设置了 `nixpkgs.hostPlatform`
（`nixos-generate-config` 会自动添加）。如果你的文件中没有这一项，请添加
`nixpkgs.hostPlatform = "x86_64-linux";`。flake 无法读取 `NIX_PATH` 中的 channel，
因此请将 `<nixpkgs/…>`、`<home-manager/…>` 这类导入改为 flake input。

生成的 flake 会跟随构建 Rikka 时所用的 nixpkgs 版本，即 NixOS unstable。如果你想继续使用稳定版，
请参阅[选择 nixpkgs](#选择-nixpkgs)。

### 2. 添加 Rikka input

在 `flake.nix` 中添加 input：

```nix
inputs = {
  nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  rikka.url = "github:project-rikka/rikka";
};
```

不要设置 `rikka.inputs.nixpkgs.follows`，原因见[选择 nixpkgs](#选择-nixpkgs)。

### 3. 添加 Rikka 模块和目录

用 Rikka 的模板模块初始化 `rikka/` 目录：

```sh
sudo mkdir /etc/nixos/rikka
cd /etc/nixos/rikka
sudo nix flake init -t github:project-rikka/rikka#modules
```

然后将模块和该目录加入系统的 `modules`：

```nix
outputs = { nixpkgs, rikka, ... }: {
  nixosConfigurations.laptop = nixpkgs.lib.nixosSystem {
    modules = [
      ./configuration.nix
      rikka.nixosModules.default
      ./rikka
    ];
  };
};
```

也可以把 `./rikka` 写在 `configuration.nix` 的 `imports` 中。

### 4. 启用 Rikka 并配置登录方式

在 `configuration.nix` 中添加：

```nix
rikka.enable = true;
```

然后选择 Rikka 的启动方式：

- **使用显示管理器。** 如果你在用 GDM、SDDM、greetd 或其他显示管理器，可以继续保留，
  在登录界面选择 **Rikka** 会话即可。
- **不使用显示管理器。** 设置 `rikka.autologin.user = "alice";` 后，开机时会跳过登录界面，
  直接以该用户身份在 tty1 上启动 Rikka。Rikka 自带锁屏界面。请先禁用其他显示管理器，
  否则会产生冲突。在未指定其他显示管理器时，NixOS 会随 `services.xserver.enable` 启用 LightDM；
  `rikka.autologin.user` 会自动替你关闭这一默认行为。

### 5. 重新构建

如果 `/etc/nixos` 是一个 Git 仓库，请先暂存新增的文件，因为 flake 会忽略未被跟踪的文件：

```sh
cd /etc/nixos
sudo git add flake.nix flake.lock rikka
```

Rikka 的软件包只存在于其二进制缓存中，因此首次重新构建时需要在命令行中指定该缓存。然后重新构建并重启：

```sh
sudo nixos-rebuild switch --flake /etc/nixos \
  --option extra-substituters https://rikka.cachix.org \
  --option extra-trusted-public-keys rikka.cachix.org-1:2xcLHbndKr7Wgm8QhuEwRiZ6mmsfVmbPF0j+dpM22ys=
```

Rikka 模块会把该缓存加入 `nix.settings.substituters` 和 `nix.settings.trusted-public-keys`，因此之后的重新构建
无需这些选项。首次构建需要下载 Rikka 的软件包以及构建它们所用的 nixpkgs 版本，因此会花费较长时间。

## 位于 /etc/nixos 之外的配置

「设置」和「软件包」应用会编辑 `rikka/` 中的模块，并以 root 身份重新构建你的 flake。
请为 Rikka 指定这两个路径：

```nix
rikka.configuration = {
  flake = "/home/alice/nixos";
  modules = "/home/alice/nixos/hosts/laptop/rikka";
};
```

`modules` 默认为 `<flake>/rikka`，且必须位于 flake 内部。如果一个 flake 管理多台机器，
请为每台机器准备单独的目录，在其中运行 `nix flake init -t github:project-rikka/rikka#modules`
进行初始化，再从该机器的配置中导入。Rikka 写入的文件会沿用目录的所有者，
因此放在主目录下的配置仍归你所有。

与 `nixos-rebuild` 一样，Rikka 会重新构建与本机主机名同名的配置。如果 flake 中只有一个配置，
则无论名称如何都会使用它。

如果你想使用 Rikka 但不让它自动编辑配置，请设置 `rikka.configuration.flake = null;`。
此时「设置」中的系统相关页面和「软件包」应用会显示 Rikka 未管理你的配置，并且不会修改任何文件。
这种情况下不需要 `rikka/` 目录。

## 选择 nixpkgs

Rikka 的软件包是预构建的，链接的是 `github:project-rikka/rikka` 所锁定的 nixpkgs 版本。
无论你的系统使用哪个 nixpkgs，Rikka 始终使用这套库，Mesa 也不例外：在 AMD、Intel 等由 Mesa
驱动的显卡上，Rikka 使用自带的 Mesa 进行绘制，只有 NVIDIA 专有驱动来自你的系统。

- **NixOS unstable：** 设置 `nixpkgs.follows = "rikka/nixpkgs";`。这样你的系统就会使用与
  Rikka 构建时完全相同的库，两者共用同一份 Mesa，并同步更新，避免不必要的重新构建。
- **稳定版：** 保留你自己的 `nixpkgs.url`，例如 `github:NixOS/nixpkgs/nixos-26.05`。
  Rikka 会继续使用自带的库和 Mesa，系统的其余部分则使用你所选版本中的显卡驱动。
- **切勿**设置 `rikka.inputs.nixpkgs.follows = "nixpkgs";`。这会让 Rikka 的预构建程序
  重新链接到另一套库，可能导致其无法运行。

## 选择应用

该模块始终会安装 Rikka 桌面及其核心应用，其他应用均为可选。运行以下命令查看列表：

```sh
nix eval --json github:project-rikka/rikka#catalog
```

凡是 `offer` 不为 `required` 的条目都是可选应用。

可通过以下任一方式启用可选应用（同一个应用不要同时用两种方式）：

- 在「软件包」应用的 **Rikka 应用**中勾选。你的选择会写入 `rikka/apps.nix` 并自动重新构建。
- 在你自己的配置中启用，例如 `rikka.apps.music.enable = true;`。

## Rikka 代为写入的设置

「设置」和「软件包」应用会把以下选项写入 `rikka/` 中的模块。在 Rikka 中修改某个选项之前，
请先删除你自己配置中对该选项的定义；否则两处定义优先级相同，NixOS 会报告定义冲突。

| Rikka 中的位置 | 选项 |
|---|---|
| 用户 | `users.users.<you>.description` |
| 系统 | `networking.hostName`、`boot.loader.systemd-boot.configurationLimit`、`nix.gc.*`、`nix.optimise.automatic`、`nix.settings.experimental-features`、`nixpkgs.config.allowUnfree` |
| 日期和时间 | `time.timeZone`、`time.hardwareClockInLocalTime`、`services.automatic-timezoned.enable`、`services.timesyncd.enable`、`networking.timeServers` |
| 语言与地区、键盘 | `i18n.defaultLocale`、`i18n.extraLocaleSettings.LC_MESSAGES`、`console.keyMap`、`services.xserver.xkb.layout`、`services.xserver.xkb.variant`、`i18n.inputMethod.fcitx5.addons` |
| 电源和电池 | `services.logind.settings.Login.*`、`services.upower.*` |
| 远程桌面 | `security.pam.services.rikka-remote`、防火墙 UDP 端口 |
| 软件包 | `environment.systemPackages`、你安装的 `programs.*` 和 `services.*`、`rikka.apps.*` |

`environment.systemPackages` 这类列表会与你自己的定义合并，因此不会冲突。

## 输入法

Rikka 会自行启动 fcitx5 并显示其候选窗口。如需输入中文、日语、韩语或越南语，请启用 fcitx5，
并禁用它的自启动服务，以免启动两次：

```nix
i18n.inputMethod = {
  enable = true;
  type = "fcitx5";
  fcitx5.waylandFrontend = true;
  fcitx5.addons = [ pkgs.qt6Packages.fcitx5-chinese-addons ];
};
systemd.user.units."app-org.fcitx.Fcitx5@autostart.service".enable = false;
```

更多 fcitx5 插件可以直接在「设置」的**键盘**中添加。

## 显卡驱动

Intel 和 AMD 显卡使用 NixOS 的默认设置即可开箱即用（Rikka 会自动启用 `hardware.graphics.enable`）。

NVIDIA 显卡请使用开源内核模块并启用模式设置：

```nix
services.xserver.videoDrivers = [ "nvidia" ];
hardware.nvidia = {
  open = true;
  modesetting.enable = true;
  package = config.boot.kernelPackages.nvidiaPackages.latest;
};
nixpkgs.config.allowUnfree = true;
```

## 与 Rikka 冲突的组件

- **PulseAudio。** Rikka 使用 PipeWire。请删除 `services.pulseaudio.enable = true;`，
  两者同时启用时 NixOS 会拒绝构建。
- **TLP 和 auto-cpufreq。** 只有在两者都未启用时，Rikka 才会启用 `power-profiles-daemon`。
  其中任何一个在运行期间，Rikka 的电源模式控制都不可用。
- **在设置 `rikka.autologin.user` 的同时使用其他显示管理器。** NixOS 会中止构建并报告冲突。
  两者只能选其一。

## 更新

「软件包」应用会更新整个 flake（相当于运行 `nix flake update`）并重新构建。
进度和日志会显示在通知以及「系统更新」应用中。

在终端中更新：

```sh
cd /etc/nixos
sudo nix flake update
sudo nixos-rebuild switch --flake /etc/nixos
```

如果只想更新 Rikka，请运行 `sudo nix flake update rikka`。

## 从 project-rikka/packages 迁移

Rikka 以前通过 flake `github:project-rikka/packages` 发布，它现在只转发到 `github:project-rikka/rikka`，
之后将被删除。请把 `flake.nix` 中的 input 改为 `rikka.url = "github:project-rikka/rikka";`，运行
`sudo nix flake update rikka`，并带上[重新构建](#5-重新构建)中的二进制缓存选项重新构建一次。

## 卸载 Rikka

1. 删除 `rikka.enable`、`rikka.autologin.user` 以及其他所有 `rikka.*` 选项。
2. 从 `modules` 中移除 `rikka.nixosModules.default` 和 `./rikka`。
3. 移除 `rikka` input。如果 `nixpkgs` 跟随的是 `rikka/nixpkgs`，请改为直接指定 nixpkgs 的 URL。
4. 删除 `rikka/` 目录，然后重新构建。

## 故障排除

**「设置」提示“Rikka does not manage this system's configuration”。**
`rikka.configuration.flake` 为 `null`，或者系统构建时没有包含 Rikka 模块。请设置该选项并重新构建。

**「设置」提示目录“does not hold Rikka's modules”。**
`rikka.configuration.modules` 指定的目录中没有 `default.nix`。请在该目录中运行
`nix flake init -t github:project-rikka/rikka#modules` 生成模块。

**重新构建失败，提示“… is published only in Rikka's binary cache”。**
Nix 没有使用 `https://rikka.cachix.org`。请带上[重新构建](#5-重新构建)中的选项重新构建一次，之后 Rikka
模块会一直保持该缓存的设置。不在 `nix.settings.trusted-users` 中的用户无法添加 substituter，因此请以
root 身份重新构建。

**重新构建失败，提示“path '…/rikka/default.nix' does not exist”。**
文件确实存在，但未被 Git 跟踪。请在 flake 中运行 `git add rikka`。

**会话启动后又退回控制台。**
使用 `journalctl -b -u rikka-autologin` 查看日志；如果使用的是显示管理器，则运行
`journalctl -b --user`。常见原因是缺少 Vulkan 1.3 驱动，或显卡不支持 KMS。

## 选项参考

| 选项 | 默认值 | 说明 |
|---|---|---|
| `rikka.enable` | `false` | 安装并启用 Rikka 桌面。 |
| `rikka.apps.<id>.enable` | `false` | 安装可选应用 `<id>`。 |
| `rikka.autologin.user` | `null` | 开机时跳过登录界面，以该用户身份在 tty1 上启动 Rikka。 |
| `rikka.terminal.prompt.enable` | `true` | 为 Rikka 终端中的 bash、zsh 和 fish 启用 Rikka 的 starship 提示符。`~/.config/starship.toml` 会取代预设；启用 `programs.starship.enable` 则交由该模块接管。 |
| `rikka.configuration.flake` | `"/etc/nixos"` | Rikka 重新构建的 flake。设为 `null` 则禁用配置自动编辑。 |
| `rikka.configuration.modules` | `"<flake>/rikka"` | flake 内存放 Rikka 所写模块的目录。 |
