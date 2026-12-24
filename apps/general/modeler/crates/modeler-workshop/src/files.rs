use std::path::Path;
use std::sync::Arc;

use modeler_assistant::{ExportOrder, NewOrder, OpenOrder, SaveOrder, Start};
use modeler_bodies::Body;
use modeler_project::Project;
use rikka_model::rk3d::{FromFile, Purpose, UnityContents, to_model, to_unity_package};
use rikka_model::{Export, ModelFile, Warning};
use rikka_rk3d::{Document, EXTENSION, Key, ModelId, ModelInfo, ModelKind};
use rikka_tool::Reply;

use crate::workshop::Desk;
use crate::{Told, listed, words};

const MOST_WARNINGS: usize = 12;
const UNITY: &str = "unitypackage";

fn is_own(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == EXTENSION)
}

fn told(warnings: &[Warning]) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    let mut lines: Vec<String> = warnings
        .iter()
        .map(|warning| format!("- {warning}"))
        .collect();
    lines.dedup();
    let more = lines.len().saturating_sub(MOST_WARNINGS);
    lines.truncate(MOST_WARNINGS);
    if more > 0 {
        lines.push(format!("- and {more} more"));
    }
    format!("\nWhat did not come along:\n{}", lines.join("\n"))
}

impl Desk {
    fn may_leave(&self, discard: bool) -> Told<()> {
        match self.is_modified() && !discard {
            true => Err(
                "the open model has unsaved changes; save it first, or say to discard them"
                    .to_owned(),
            ),
            false => Ok(()),
        }
    }

    pub(crate) fn begin(&mut self, order: &NewOrder) -> Told<Reply> {
        self.may_leave(false)?;
        if !is_own(&order.path) {
            return Err(format!("`path` has to end in .{EXTENSION}"));
        }
        if order.path.exists() {
            return Err(format!("{} exists already", order.path.display()));
        }
        let body = match order.body {
            Start::Female => Some(Body::Female),
            Start::Male => Some(Body::Male),
            Start::None => None,
        };
        let document = match body {
            Some(body) => body.figure(order.name.as_str()).map_err(words)?,
            None => {
                let kind = order.kind.unwrap_or(ModelKind::Prop);
                let id = ModelId::random().map_err(words)?;
                Document::new(ModelInfo::new(id, kind, order.name.as_str()))
            }
        };
        if let Some(folder) = order.path.parent() {
            std::fs::create_dir_all(folder)
                .map_err(|error| format!("failed to make {}: {error}", folder.display()))?;
        }
        let mut project =
            Project::begin(document, "New", self.author, &self.folder).map_err(words)?;
        project.save(Some(&order.path), false).map_err(words)?;
        self.replace(project);
        self.overview()
    }

    pub(crate) fn take(&mut self, order: &OpenOrder) -> Told<Reply> {
        if let Some(name) = &order.outfit {
            return self.dress(&order.path, name);
        }
        self.may_leave(order.discard)?;
        if is_own(&order.path) {
            self.turn_to(&order.path)?;
            return self.overview();
        }
        let file = ModelFile::new(&order.path);
        let converted = FromFile::new(&file, rikka_model::registry())
            .convert()
            .map_err(words)?;
        let project = Project::begin(converted.document, "Taken over", self.author, &self.folder)
            .map_err(words)?;
        self.replace(project);
        let note = "\nIt has no .rk3d file yet; save it with a `path`.";
        Ok(self
            .overview()?
            .appended(&format!("{}{note}", told(&converted.warnings))))
    }

    fn dress(&mut self, path: &Path, name: &str) -> Told<Reply> {
        let before = self.document()?;
        let mut document = (*before).clone();
        let added = FromFile::new(&ModelFile::new(path), rikka_model::registry())
            .add_outfit(&mut document, name)
            .map_err(words)?;
        let parts = document
            .outfits
            .get(&added.outfit)
            .map(|outfit| listed(outfit.parts.keys()))
            .unwrap_or_default();
        self.keep(name, document, &[&before])?;
        Ok(Reply::new(format!(
            "Added the outfit {} with {parts}.{}",
            added.outfit,
            told(&added.warnings)
        )))
    }

    pub(crate) fn save(&mut self, order: &SaveOrder) -> Told<Reply> {
        if order.path.as_deref().is_some_and(|path| !is_own(path)) {
            return Err(format!(
                "`path` has to end in .{EXTENSION}; other formats are written by Export"
            ));
        }
        let project = self.project_mut()?;
        let path = project
            .save(order.path.as_deref(), order.anyway)
            .map_err(words)?;
        self.show();
        Ok(Reply::new(format!("Saved to {}.", path.display())))
    }

    pub(crate) fn outfit(&self, asked: Option<&Key>) -> Told<Option<Key>> {
        let document = self.document()?;
        match asked {
            None => Ok(document.info.default_outfit.clone()),
            Some(key) if key.as_str() == "body" => Ok(None),
            Some(key) if document.outfits.contains_key(key) => Ok(Some(key.clone())),
            Some(key) => Err(format!(
                "there is no outfit \"{key}\"; there are body, {}",
                listed(document.outfits.keys())
            )),
        }
    }

    pub(crate) fn export(&mut self, order: &ExportOrder) -> Told<Reply> {
        let document: Arc<Document> = self.document()?;
        let extension = order.path.extension().unwrap_or_default().to_string_lossy();
        let extension = extension.to_lowercase();
        if extension == UNITY {
            let package =
                to_unity_package(&document, &UnityContents::whole(&document)).map_err(words)?;
            rikka_fs::replace(&order.path, &package.bytes)
                .map_err(|error| format!("failed to write {}: {error}", order.path.display()))?;
            let needs = listed(
                package
                    .needs
                    .iter()
                    .map(|need| format!("{} {} or newer", need.name(), need.version())),
            );
            return Ok(Reply::new(format!(
                "Wrote {}. The Unity project needs {needs}.{}",
                order.path.display(),
                told(&package.warnings)
            )));
        }
        let registry = rikka_model::registry();
        if registry.exporter_for(&order.path).is_none() {
            return Err(format!(
                "no format ends in .{extension}; use {} or {UNITY}",
                listed(registry.export_extensions())
            ));
        }
        let purpose = match extension.as_str() {
            "vrm" => Purpose::Vrm,
            "pmx" => Purpose::Mmd,
            _ => Purpose::Engine,
        };
        let outfit = self.outfit(order.outfit.as_ref())?;
        let model = to_model(&document, outfit.as_ref(), purpose).map_err(words)?;
        let mut warnings = model.warnings.clone();
        warnings.extend(
            Export::new(&model, registry)
                .to_file(&order.path)
                .map_err(words)?,
        );
        Ok(Reply::new(format!(
            "Wrote {} in {}.{}",
            order.path.display(),
            outfit.map_or_else(
                || "the bare body".to_owned(),
                |outfit| format!("the outfit {outfit}")
            ),
            told(&warnings)
        )))
    }
}
