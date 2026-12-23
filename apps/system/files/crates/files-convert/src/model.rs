use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rikka_model::rk3d::{FromFile, Purpose, UnityContents, to_model, to_unity_package};
use rikka_model::{
    DirectorySink, Export, ExportOptions, Import, MemorySink, Model, ModelFile, Progress, Sink,
    Warning, registry,
};
use rikka_rk3d::{Document, EXTENSION, Overwrite};
use rikka_types::{CancelToken, Flow};

use crate::error::ConvertError;
use crate::landing::Landing;
use crate::progress::Watch;
use crate::target::{ModelFormat, extension_of};

const READ_SHARE: f32 = 0.6;
const BODY: &str = "Body";

pub(crate) fn convert_model(
    source: &Path,
    format: ModelFormat,
    folder: &Path,
    name: &str,
    watch: &Watch,
) -> Result<PathBuf, ConvertError> {
    match format {
        ModelFormat::Rk3d => to_document(source, folder, name, watch),
        ModelFormat::Unity => to_unity(source, folder, name, watch),
        _ if is_document(source) => every_outfit(source, format, folder, name, watch),
        _ => {
            let cancel = CancelToken::new();
            let model = Import::open(source, registry())
                .cancel(cancel.clone())
                .progress(reporting(watch, &cancel, 0.0, READ_SHARE))
                .run()?;
            let written = Written::new(&model, format, name, watch, READ_SHARE, 1.0)?;
            written.land(folder, name, watch)
        }
    }
}

fn is_document(source: &Path) -> bool {
    extension_of(&source.to_string_lossy()).eq_ignore_ascii_case(EXTENSION)
}

fn read_document(source: &Path, watch: &Watch) -> Result<Document, ConvertError> {
    let document = match is_document(source) {
        true => Document::load(source)?.document,
        false => {
            let cancel = CancelToken::new();
            let converted = FromFile::new(&ModelFile::new(source), registry())
                .cancel(cancel.clone())
                .progress(reporting(watch, &cancel, 0.0, READ_SHARE))
                .convert()?;
            report(&converted.warnings, source);
            converted.document
        }
    };
    advance(watch, READ_SHARE)?;
    Ok(document)
}

fn to_document(
    source: &Path,
    folder: &Path,
    name: &str,
    watch: &Watch,
) -> Result<PathBuf, ConvertError> {
    let document = read_document(source, watch)?;
    let landing = Landing::file(folder, name);
    document.save(landing.draft(), Overwrite::Never)?;
    advance(watch, 1.0)?;
    Ok(landing.settle()?)
}

fn to_unity(
    source: &Path,
    folder: &Path,
    name: &str,
    watch: &Watch,
) -> Result<PathBuf, ConvertError> {
    let document = read_document(source, watch)?;
    let package = to_unity_package(&document, &UnityContents::whole(&document))?;
    report(&package.warnings, source);
    advance(watch, 1.0)?;
    let landing = Landing::file(folder, name);
    written(landing.draft(), &package.bytes)?;
    Ok(landing.settle()?)
}

fn every_outfit(
    source: &Path,
    format: ModelFormat,
    folder: &Path,
    name: &str,
    watch: &Watch,
) -> Result<PathBuf, ConvertError> {
    let document = read_document(source, watch)?;
    let purpose = match format {
        ModelFormat::Vrm => Purpose::Vrm,
        ModelFormat::Pmx => Purpose::Mmd,
        _ => Purpose::Engine,
    };
    let stem = rikka_format::name_stem(name);
    let mut outfits: Vec<(Option<&rikka_rk3d::Key>, String)> = document
        .outfits
        .iter()
        .map(|(key, outfit)| {
            let label = match outfit.definition.name.is_empty() {
                true => key.as_str(),
                false => &outfit.definition.name,
            };
            (Some(key), format!("{stem} {}", in_file_name(label)))
        })
        .collect();
    if outfits.is_empty() {
        outfits.push((None, format!("{stem} {BODY}")));
    }
    let step = (1.0 - READ_SHARE) / outfits.len() as f32;
    let share = |index: usize| READ_SHARE + step * index as f32;
    if let [(outfit, _)] = outfits[..] {
        let model = to_model(&document, outfit, purpose)?;
        report(&model.warnings, source);
        let written = Written::new(&model, format, name, watch, share(0), 1.0)?;
        return written.land(folder, name, watch);
    }
    let landing = Landing::directory(folder, stem)?;
    for (index, (outfit, label)) in outfits.iter().enumerate() {
        let model = to_model(&document, *outfit, purpose)?;
        report(&model.warnings, source);
        let file = format!("{label}.{}", format.extension());
        let (from, to) = (share(index), share(index + 1));
        let written = Written::new(&model, format, &file, watch, from, to)?;
        written.land(landing.draft(), &file, watch)?;
    }
    Ok(landing.settle()?)
}

fn in_file_name(label: &str) -> String {
    let kept: String = label
        .chars()
        .map(|found| match found.is_control() || found == '/' {
            true => '_',
            false => found,
        })
        .collect();
    kept.trim().to_owned()
}

struct Written {
    bytes: Vec<u8>,
    resources: Arc<MemorySink>,
}

impl Written {
    fn new(
        model: &Model,
        format: ModelFormat,
        name: &str,
        watch: &Watch,
        from: f32,
        to: f32,
    ) -> Result<Written, ConvertError> {
        let cancel = CancelToken::new();
        let resources = Arc::new(MemorySink::new());
        let exported = Export::new(model, registry())
            .sink(Arc::clone(&resources) as Arc<dyn Sink>)
            .options(ExportOptions::new().embed_resources(format != ModelFormat::Gltf))
            .cancel(cancel.clone())
            .progress(reporting(watch, &cancel, from, to))
            .to_bytes(name)?;
        report(&exported.warnings, Path::new(name));
        Ok(Written {
            bytes: exported.bytes,
            resources,
        })
    }

    fn land(self, folder: &Path, name: &str, watch: &Watch) -> Result<PathBuf, ConvertError> {
        if watch.is_cancelled() {
            return Err(ConvertError::Cancelled);
        }
        if self.resources.is_empty() {
            let landing = Landing::file(folder, name);
            written(landing.draft(), &self.bytes)?;
            return Ok(landing.settle()?);
        }
        let landing = Landing::directory(folder, rikka_format::name_stem(name))?;
        written(&landing.draft().join(name), &self.bytes)?;
        let sink = DirectorySink::new(landing.draft());
        for uri in self.resources.names() {
            if let Some(bytes) = self.resources.get(&uri) {
                sink.write(&uri, &bytes)?;
            }
        }
        Ok(landing.settle()?)
    }
}

fn report(warnings: &[Warning], source: &Path) {
    for warning in warnings {
        tracing::info!(%warning, source = %source.display(), "model conversion warning");
    }
}

fn advance(watch: &Watch, reached: f32) -> Result<(), ConvertError> {
    match watch.reached(reached) {
        Flow::Cancel => Err(ConvertError::Cancelled),
        Flow::Continue => Ok(()),
    }
}

fn reporting(
    watch: &Watch,
    cancel: &CancelToken,
    from: f32,
    to: f32,
) -> impl Fn(Progress) + Send + Sync + 'static {
    let watch = watch.clone();
    let cancel = cancel.clone();
    let furthest = AtomicU32::new(from.to_bits());
    move |progress: Progress| {
        let reached = from + (to - from) * progress.fraction;
        let shown = f32::from_bits(furthest.fetch_max(reached.to_bits(), Ordering::Relaxed));
        if watch.reached(shown.max(reached)) == Flow::Cancel {
            cancel.cancel();
        }
    }
}

fn written(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
