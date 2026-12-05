use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use windows_prefix::{Access, Grant, Prefix};
use windows_runner::Runner;
use windows_runtime::{InstalledRuntime, RuntimeId};
use windows_settings::{
    DisplayDriver, Gamescope, LaunchSettings, MangoHud, OverlayDetail, OverlayPosition,
    ScaleFilter, WindowMode,
};
use windows_umu_database::UmuId;
use windows_vdf::Verb;

use crate::capabilities::{Capabilities, Feature, HdrSwitch, Reason, Support};
use crate::environment::{self, Environment};
use crate::error::{Error, Result};
use crate::host::Host;
use crate::target::Target;

const DEFAULT_UMU_ID: &str = "umu-default";

const ENABLED: &str = "1";

const WINESERVER: &str = "files/bin/wineserver";

#[derive(Clone, Copy, Debug)]
pub struct Context<'a> {
    pub runner: &'a Runner,
    pub runtime: &'a InstalledRuntime,
    pub prefix: &'a Prefix,
    pub grants: &'a [Grant],
    pub host: &'a Host,
    pub capabilities: &'a Capabilities,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Program,
    Concurrent,
    Setup,
    Tool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub target: Target,
    pub arguments: Vec<OsString>,
    pub working_directory: Option<String>,
    pub kind: Kind,
    pub settings: LaunchSettings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: BTreeMap<OsString, OsString>,
    pub cwd: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub feature: Feature,
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub command: Command,
    pub skipped: Vec<Skipped>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wineserver {
    Kill,
    Wait,
}

impl Wineserver {
    fn flag(self) -> &'static str {
        match self {
            Wineserver::Kill => "-k",
            Wineserver::Wait => "-w",
        }
    }
}

impl Kind {
    fn verb(self) -> Verb {
        match self {
            Kind::Program | Kind::Setup => Verb::WaitForExitAndRun,
            Kind::Concurrent => Verb::Run,
            Kind::Tool => Verb::RunInPrefix,
        }
    }
}

struct Builder<'a> {
    capabilities: &'a Capabilities,
    env: Environment,
    skipped: Vec<Skipped>,
}

impl Builder<'_> {
    fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.env.insert(name.into(), value.into());
    }

    fn offers(&mut self, feature: Feature) -> bool {
        match self.capabilities.support(feature) {
            Support::Available => true,
            Support::Unavailable(reason) => {
                self.skipped.push(Skipped {
                    feature,
                    reason: reason.clone(),
                });
                false
            }
        }
    }
}

pub fn plan(
    context: &Context<'_>,
    request: &Request,
    parent: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<Plan> {
    let Context {
        runner,
        runtime,
        prefix,
        grants,
        host,
        capabilities,
    } = *context;
    let settings = &request.settings;
    settings.validate()?;
    check_runtime(runner, runtime)?;
    let resolved = request
        .target
        .resolve(prefix, grants, request.working_directory.as_deref())?;
    let identity = settings
        .protonfixes
        .as_deref()
        .map(str::parse::<UmuId>)
        .transpose()?;

    let mut builder = Builder {
        capabilities,
        env: container_environment(context, resolved.install.as_deref(), parent)?,
        skipped: Vec::new(),
    };

    if capabilities.has(Feature::Protonfixes) {
        builder.set(
            "UMU_ID",
            identity.as_ref().map_or(DEFAULT_UMU_ID, UmuId::as_str),
        );
    } else if identity.is_some() {
        builder.offers(Feature::Protonfixes);
    }
    if let Some(app_id) = identity.as_ref().and_then(UmuId::steam_app_id) {
        for variable in ["SteamAppId", "SteamGameId", "STEAM_COMPAT_APP_ID"] {
            builder.set(variable, app_id.to_string());
        }
    }

    let wayland =
        settings.display.driver == DisplayDriver::Wayland && builder.offers(Feature::WaylandDriver);
    if wayland {
        builder.set("PROTON_ENABLE_WAYLAND", ENABLED);
    }

    let mut wrapper_head = Vec::new();
    if matches!(request.kind, Kind::Program | Kind::Concurrent) {
        present(&mut builder, settings, host, wayland, &mut wrapper_head);
    }

    for (name, value) in &settings.environment {
        builder.set(name, value.as_str());
    }

    let verb = request.kind.verb();
    let mut argv = wrapper_head;
    argv.push(host.wrapper().as_os_str().to_owned());
    argv.extend(runtime.command(verb));
    argv.extend(runner.manifest.commandline.argv(&runner.path, verb));
    argv.push(resolved.windows_path.into());
    argv.extend(request.arguments.iter().cloned());
    Ok(Plan {
        command: command(argv, builder.env, resolved.cwd),
        skipped: builder.skipped,
    })
}

pub fn plan_wineserver(
    context: &Context<'_>,
    action: Wineserver,
    parent: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<Command> {
    let Context {
        runner,
        runtime,
        prefix,
        host,
        ..
    } = *context;
    check_runtime(runner, runtime)?;
    let wineserver = runner.path.join(WINESERVER);
    if !wineserver.is_file() {
        return Err(Error::NoWineserver(wineserver));
    }
    let mut env = container_environment(context, None, parent)?;
    env.insert("WINEPREFIX".into(), shareable(&prefix.wine_prefix())?);
    let mut argv = vec![host.wrapper().as_os_str().to_owned()];
    argv.extend(runtime.command(Verb::RunInPrefix));
    argv.push(wineserver.into_os_string());
    argv.push(action.flag().into());
    Ok(command(argv, env, prefix.root().to_path_buf()))
}

fn container_environment(
    context: &Context<'_>,
    install: Option<&Path>,
    parent: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<Environment> {
    let Context {
        runner,
        runtime,
        prefix,
        grants,
        ..
    } = *context;
    let mut env = environment::scrub(parent);
    let mut set = |name: &str, value: OsString| {
        env.insert(name.into(), value);
    };
    set("STEAM_COMPAT_DATA_PATH", shareable(prefix.root())?);
    set("STEAM_COMPAT_CLIENT_INSTALL_PATH", OsString::new());
    set(
        "STEAM_COMPAT_TOOL_PATHS",
        joined([runner.path.as_path(), runtime.path.as_path()])?,
    );
    set("PRESSURE_VESSEL_HOME", shareable(&prefix.home())?);
    if let Some(install) = install {
        set("STEAM_COMPAT_INSTALL_PATH", shareable(install)?);
    }
    for (access, variable) in [
        (Access::ReadOnly, "PRESSURE_VESSEL_FILESYSTEMS_RO"),
        (Access::ReadWrite, "PRESSURE_VESSEL_FILESYSTEMS_RW"),
    ] {
        let paths: Vec<&Path> = grants
            .iter()
            .filter(|grant| grant.access == access)
            .map(|grant| grant.host_path.as_path())
            .collect();
        if !paths.is_empty() {
            set(variable, joined(paths)?);
        }
    }
    Ok(env)
}

fn command(argv: Vec<OsString>, mut env: Environment, cwd: PathBuf) -> Command {
    env.insert("PWD".into(), cwd.as_os_str().to_owned());
    let mut argv = argv.into_iter();
    let program = PathBuf::from(argv.next().expect("the command names the host wrapper"));
    Command {
        program,
        args: argv.collect(),
        env,
        cwd,
    }
}

fn present(
    builder: &mut Builder<'_>,
    settings: &LaunchSettings,
    host: &Host,
    wayland: bool,
    head: &mut Vec<OsString>,
) {
    let gamescope = match &settings.gamescope {
        Some(options) if builder.offers(Feature::Gamescope) => {
            host.gamescope().map(|program| (options, program))
        }
        _ => None,
    };
    let hdr_output = wayland || gamescope.is_some();
    if settings.display.hdr && !hdr_output {
        builder.skipped.push(Skipped {
            feature: Feature::Hdr,
            reason: Reason::NoHdrOutput,
        });
    }
    let hdr = settings.display.hdr && hdr_output;
    if hdr {
        match builder.capabilities.hdr_switch() {
            HdrSwitch::ProtonEnableHdr => builder.set("PROTON_ENABLE_HDR", ENABLED),
            HdrSwitch::DxvkHdr => builder.set("DXVK_HDR", ENABLED),
        }
    }

    let mut mangoapp = false;
    if let Some(overlay) = settings.mangohud {
        builder.set("MANGOHUD_CONFIG", mangohud_config(overlay));
        match gamescope.is_some() && host.mangoapp().is_some() {
            true => mangoapp = true,
            false => builder.set("MANGOHUD", ENABLED),
        }
    }

    let upscaling = settings.upscaling;
    for (wanted, feature, variable) in [
        (upscaling.nvapi, Feature::Nvapi, "PROTON_FORCE_NVAPI"),
        (
            upscaling.dlss_upgrade,
            Feature::DlssUpgrade,
            "PROTON_DLSS_UPGRADE",
        ),
        (
            upscaling.fsr4_upgrade,
            Feature::Fsr4Upgrade,
            "PROTON_FSR4_UPGRADE",
        ),
        (
            upscaling.xess_upgrade,
            Feature::XessUpgrade,
            "PROTON_XESS_UPGRADE",
        ),
        (
            settings.shader_async,
            Feature::ShaderAsync,
            "PROTON_DXVK_GPLASYNC",
        ),
    ] {
        if wanted && builder.offers(feature) {
            builder.set(variable, ENABLED);
        }
    }

    if let Some((options, program)) = gamescope {
        head.push(program.as_os_str().to_owned());
        head.extend(gamescope_args(options, wayland, hdr, mangoapp));
    }
}

fn gamescope_args(options: &Gamescope, wayland: bool, hdr: bool, mangoapp: bool) -> Vec<OsString> {
    let mut args: Vec<String> = Vec::new();
    if let Some(output) = options.output {
        args.extend(["-W".into(), output.width().to_string()]);
        args.extend(["-H".into(), output.height().to_string()]);
    }
    if let Some(render) = options.render {
        args.extend(["-w".into(), render.width().to_string()]);
        args.extend(["-h".into(), render.height().to_string()]);
    }
    let filter = match options.filter {
        ScaleFilter::Linear => "linear",
        ScaleFilter::Nearest => "nearest",
        ScaleFilter::Fsr => "fsr",
        ScaleFilter::Nis => "nis",
        ScaleFilter::Pixel => "pixel",
    };
    args.extend(["-F".into(), filter.into()]);
    if matches!(options.filter, ScaleFilter::Fsr | ScaleFilter::Nis) {
        args.extend(["--sharpness".into(), options.sharpness.value().to_string()]);
    }
    if let Some(limit) = options.frame_limit {
        args.extend(["--framerate-limit".into(), limit.to_string()]);
    }
    match options.mode {
        WindowMode::Windowed => {}
        WindowMode::Borderless => args.push("-b".into()),
        WindowMode::Fullscreen => args.push("-f".into()),
    }
    for (enabled, flag) in [
        (options.adaptive_sync, "--adaptive-sync"),
        (hdr, "--hdr-enabled"),
        (wayland, "--expose-wayland"),
        (mangoapp, "--mangoapp"),
    ] {
        if enabled {
            args.push(flag.into());
        }
    }
    args.push("--".into());
    args.into_iter().map(OsString::from).collect()
}

fn mangohud_config(overlay: MangoHud) -> String {
    let preset = match overlay.detail {
        OverlayDetail::FrameRate => Some("preset=1"),
        OverlayDetail::Basic => None,
        OverlayDetail::Detailed => Some("preset=3"),
        OverlayDetail::Full => Some("preset=4"),
    };
    let position = match overlay.position {
        OverlayPosition::TopLeft => "position=top-left",
        OverlayPosition::TopRight => "position=top-right",
        OverlayPosition::BottomLeft => "position=bottom-left",
        OverlayPosition::BottomRight => "position=bottom-right",
    };
    preset
        .into_iter()
        .chain([position])
        .collect::<Vec<_>>()
        .join(",")
}

fn check_runtime(runner: &Runner, runtime: &InstalledRuntime) -> Result<()> {
    let wanted = RuntimeId::required_by(&runner.manifest)?.ok_or_else(|| Error::NoRuntime {
        runner: runner.name.clone(),
    })?;
    if wanted != runtime.id {
        return Err(Error::RuntimeMismatch {
            runner: runner.name.clone(),
            wanted: wanted.name(),
            given: runtime.id.name(),
        });
    }
    Ok(())
}

fn shareable(path: &Path) -> Result<OsString> {
    if path.as_os_str().as_bytes().contains(&b':') {
        return Err(Error::Unshareable(path.to_path_buf()));
    }
    Ok(path.as_os_str().to_owned())
}

fn joined<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Result<OsString> {
    let mut joined = OsString::new();
    for (index, path) in paths.into_iter().enumerate() {
        if index > 0 {
            joined.push(OsStr::new(":"));
        }
        joined.push(shareable(path)?);
    }
    Ok(joined)
}
