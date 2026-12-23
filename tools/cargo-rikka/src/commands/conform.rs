use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use anyhow::{Context, Result, bail};

use super::Workshop;
use crate::actions::rustc::{self, Artifact, Emit, Inputs};
use crate::plan::{Goal, Mode, Plan, Variant};
use crate::tree::{Digest, File};

const LOG: &str = "RIKKA_CONFORM_LOG";
const SHOWN: usize = 20;
const IDLE_SCRIPT: &str = "#!/bin/sh\n";

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Record {
    package: String,
    crate_name: String,
    edition: String,
    kind: String,
    features: Vec<String>,
    dependencies: Vec<String>,
    settings: BTreeMap<String, String>,
}

impl Record {
    fn read(package: String, arguments: &[String]) -> Option<Self> {
        let mut record = Self {
            package,
            ..Self::default()
        };
        let mut kinds = Vec::new();
        let mut codegen = BTreeMap::new();
        let mut words = arguments.iter();
        while let Some(word) = words.next() {
            let joined = |flag: &str| word.strip_prefix(flag).map(str::to_owned);
            let mut value = |flag: &str| match word == flag {
                true => words.next().cloned(),
                false => word
                    .strip_prefix(flag)
                    .and_then(|rest| rest.strip_prefix('='))
                    .map(str::to_owned),
            };
            if let Some(name) = value("--crate-name") {
                record.crate_name = name;
            } else if let Some(edition) = value("--edition") {
                record.edition = edition;
            } else if let Some(kind) = value("--crate-type") {
                kinds.push(kind);
            } else if let Some(cfg) = value("--cfg") {
                record.features.extend(
                    cfg.strip_prefix("feature=")
                        .map(|name| name.trim_matches('"').to_owned()),
                );
            } else if let Some(dependency) = value("--extern") {
                let name = dependency.split('=').next().unwrap_or_default();
                record
                    .dependencies
                    .push(name.rsplit(':').next().unwrap_or(name).to_owned());
            } else if word == "--test" {
                kinds.push("test".to_owned());
            } else if word == "-C" || word == "-Z" {
                codegen.extend(words.next().and_then(|setting| pair(setting)));
            } else if let Some(setting) = joined("-C").or_else(|| joined("-Z")) {
                codegen.extend(pair(&setting));
            }
        }
        if record.crate_name.is_empty() {
            return None;
        }
        record.features.sort();
        record.dependencies.sort();
        record.dependencies.dedup();
        record.kind = ["test", "proc-macro", "lib", "rlib", "bin"]
            .into_iter()
            .find(|kind| kinds.iter().any(|found| found == kind))
            .unwrap_or_default()
            .to_owned();
        let is_test = record.kind == "test";
        let level = codegen.remove("opt-level").unwrap_or("0".to_owned());
        let checked = match level.as_str() {
            "0" => "on",
            _ => "off",
        };
        let assertions = codegen
            .remove("debug-assertions")
            .unwrap_or_else(|| checked.to_owned());
        let overflow = codegen
            .remove("overflow-checks")
            .unwrap_or_else(|| assertions.clone());
        let mut set = |name: &str, value: String| record.settings.insert(name.to_owned(), value);
        set("debug-assertions", assertions);
        set("overflow-checks", overflow);
        set(
            "debuginfo",
            codegen.remove("debuginfo").unwrap_or("0".to_owned()),
        );
        set(
            "panic",
            codegen.remove("panic").unwrap_or("unwind".to_owned()),
        );
        if !is_test {
            set("opt-level", level);
            set(
                "codegen-backend",
                codegen
                    .remove("codegen-backend")
                    .unwrap_or("llvm".to_owned()),
            );
        }
        Some(record)
    }
}

fn pair(setting: &str) -> Option<(String, String)> {
    let (name, value) = setting.split_once('=')?;
    Some((name.to_owned(), value.to_owned()))
}

pub(crate) fn conform(shop: &Workshop) -> Result<bool> {
    let goal = Goal::Test { compile_only: true };
    let cargo = shop.cargo();
    let plan = Plan::new(&cargo, &goal, Variant::default(), &[])?;
    let mut ours = BTreeMap::new();
    for &index in &plan.order {
        if plan.units[index].mode != Mode::RunCustomBuild {
            *ours.entry(planned(shop, &plan, index)?).or_insert(0usize) += 1;
        }
    }

    let folder = tempfile::tempdir().context("failed to make a scratch folder")?;
    let log = folder.path().join("log");
    std::fs::create_dir(&log)?;
    let status = Command::new(shop.checkout.toolchain.program("cargo"))
        .args(["test", "--no-run", "--tests", "--workspace", "--quiet"])
        .current_dir(&shop.checkout.workspace)
        .env("CARGO_TARGET_DIR", folder.path().join("target"))
        .env("CARGO_INCREMENTAL", "0")
        .env("RUSTC", shop.checkout.toolchain.program("rustc"))
        .env("RUSTC_WRAPPER", std::env::current_exe()?)
        .env(LOG, &log)
        .stdout(Stdio::null())
        .status()
        .context("failed to start cargo")?;
    if !status.success() {
        bail!("cargo did not finish its dry build: {status}");
    }
    let mut theirs = BTreeMap::new();
    for entry in std::fs::read_dir(&log)? {
        let (package, arguments): (String, Vec<String>) =
            serde_json::from_slice(&std::fs::read(entry?.path())?)?;
        if let Some(record) = Record::read(package, &arguments) {
            *theirs.entry(record).or_insert(0usize) += 1;
        }
    }

    let missing: Vec<&Record> = theirs
        .keys()
        .filter(|record| ours.get(*record) != theirs.get(*record))
        .collect();
    let added: Vec<&Record> = ours
        .keys()
        .filter(|record| ours.get(*record) != theirs.get(*record))
        .collect();
    for (whose, records) in [("cargo", &missing), ("cargo rikka", &added)] {
        for record in records.iter().take(SHOWN) {
            eprintln!("error: only {whose} compiles {record:?}");
        }
    }
    eprintln!(
        "compared {} compilations with cargo's; {} differ",
        theirs.values().sum::<usize>(),
        missing.len().max(added.len())
    );
    Ok(missing.is_empty() && added.is_empty())
}

fn planned(shop: &Workshop, plan: &Plan, index: usize) -> Result<Record> {
    let emit = match plan.is_linkable(index) && !plan.units[index].target.is_proc_macro() {
        true => Emit::Object,
        false => Emit::Linked,
    };
    let file = File::plain(Digest::of(&[]));
    let inputs = Inputs {
        interfaces: plan.closures[index]
            .iter()
            .map(|&unit| {
                let path = rustc::output(plan, unit, Emit::Interface);
                (unit, Artifact { path, file })
            })
            .collect(),
        ..Inputs::default()
    };
    let action = rustc::compile(plan, &shop.checkout.toolchain, index, emit, &inputs)?;
    Record::read(plan.placed(index).name.clone(), &action.arguments)
        .with_context(|| format!("{} names no crate", action.label))
}

pub(crate) fn is_stand_in() -> bool {
    std::env::var_os(LOG).is_some()
}

pub(crate) fn stand_in() -> ExitCode {
    let mut words = std::env::args_os().skip(1);
    let Some(rustc) = words.next() else {
        return ExitCode::FAILURE;
    };
    let arguments: Vec<OsString> = words.collect();
    let texts: Vec<String> = arguments
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let answers = ["-vV", "--print"];
    let is_question = texts
        .iter()
        .any(|text| answers.iter().any(|answer| text.starts_with(answer)));
    if is_question || !texts.iter().any(|text| text == "--crate-name") {
        let error = Command::new(rustc).args(arguments).exec();
        eprintln!("error: failed to start rustc: {error}");
        return ExitCode::FAILURE;
    }
    match pretend(&texts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn pretend(arguments: &[String]) -> Result<()> {
    let value = |flag: &str| {
        arguments
            .iter()
            .position(|argument| argument == flag)
            .and_then(|at| arguments.get(at + 1))
    };
    let log = PathBuf::from(std::env::var_os(LOG).context("the log folder is not named")?);
    let package = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    std::fs::write(
        log.join(uuid::Uuid::new_v4().to_string()),
        serde_json::to_vec(&(package, arguments))?,
    )?;

    let name = value("--crate-name").context("a compilation names its crate")?;
    let folder = Path::new(value("--out-dir").context("a compilation names its folder")?);
    let suffix = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("extra-filename="))
        .unwrap_or_default();
    let stem = format!("{name}{suffix}");
    let kinds: Vec<&String> = arguments
        .windows(2)
        .filter(|words| words[0] == "--crate-type")
        .map(|words| &words[1])
        .collect();
    let mut outputs = vec![format!("{stem}.d")];
    if arguments.iter().any(|argument| argument == "--test")
        || kinds.iter().any(|kind| *kind == "bin")
    {
        outputs.push(stem.clone());
    }
    for kind in kinds {
        match kind.as_str() {
            "lib" | "rlib" => {
                outputs.extend([format!("lib{stem}.rlib"), format!("lib{stem}.rmeta")]);
            }
            "proc-macro" | "dylib" | "cdylib" => {
                outputs.extend([format!("lib{stem}.so"), format!("lib{stem}.rmeta")]);
            }
            "staticlib" => outputs.push(format!("lib{stem}.a")),
            _ => {}
        }
    }
    for output in outputs {
        let path = folder.join(&output);
        match output.ends_with(".d") {
            true => std::fs::write(&path, format!("{}:\n", path.display()))?,
            false => {
                std::fs::write(&path, IDLE_SCRIPT)?;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
            }
        }
        if output.ends_with(".rmeta") {
            eprintln!(
                "{}",
                serde_json::json!({ "$message_type": "artifact", "artifact": path, "emit": "metadata" })
            );
        }
    }
    Ok(())
}
