use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use animator_body::Faces;
use animator_edit::{Key, KeyId, Keyed};
use animator_garment::{Dressed, Garment};
use animator_motion::Take;
use animator_prop::{BuiltinModel, PropKind, PropMotion, PropSource};
use animator_sheet::{BoneDisplay, Sheet};
use animator_wardrobe::Wardrobe;
use rikka_model::mmd::Pmx;
use rikka_model::{Model, ModelFile};
use rikka_model_gpu::{Prepared, UploadOptions};
use rikka_renderer::Uploads;
use rustc_hash::FxHashSet;

use crate::cast::{Sheets, Subject};
use crate::playback::{Eye, Performer, TakePlayback};

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PropId(u64);

impl PropId {
    pub fn fresh() -> Self {
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropRole {
    Stage,
    Item(PropId),
}

impl PropRole {
    pub fn of(subject: Subject) -> Option<Self> {
        match subject {
            Subject::Stage => Some(Self::Stage),
            Subject::Item(id) => Some(Self::Item(id)),
            _ => None,
        }
    }

    pub fn subject(self) -> Subject {
        match self {
            Self::Stage => Subject::Stage,
            Self::Item(id) => Subject::Item(id),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub id: PropId,
    pub kind: PropKind,
    pub name: String,
    pub source: Option<PropSource>,
    pub model: Arc<Model>,
    pub faces: Arc<Faces>,
    pub display: Arc<BoneDisplay>,
    pub motion: PropMotion,
    pub take: Arc<Take>,
    pub wardrobe: Arc<Wardrobe>,
    pub rest: Option<Arc<Model>>,
}

#[derive(Debug)]
pub struct LoadedProp {
    pub prop: Prop,
    pub prepared: Prepared,
}

impl Prop {
    pub fn load(
        kind: PropKind,
        name: String,
        model: Model,
        source: Option<PropSource>,
        uploads: Option<&Uploads>,
    ) -> LoadedProp {
        let prop = Self::new(kind, name, Arc::new(model), source);
        LoadedProp {
            prepared: Prepared::with_uploads(
                Arc::clone(&prop.model),
                &UploadOptions::default(),
                uploads,
            ),
            prop,
        }
    }

    pub fn builtin(name: String, builtin: BuiltinModel, uploads: Option<&Uploads>) -> LoadedProp {
        Self::load(
            PropKind::Accessory,
            name,
            builtin.model(),
            Some(PropSource::Builtin(builtin)),
            uploads,
        )
    }

    pub fn camera(name: String) -> Self {
        Self::new(PropKind::Camera, name, Arc::default(), None)
    }

    pub fn garment(
        name: String,
        garment: Garment,
        dressed: Dressed,
        uploads: Option<&Uploads>,
    ) -> LoadedProp {
        let Dressed { rest, shown } = dressed;
        let mut loaded = Self::load(
            PropKind::Accessory,
            name,
            shown,
            Some(PropSource::Garment(garment)),
            uploads,
        );
        loaded.prop.rest = Some(Arc::new(rest));
        loaded
    }

    pub fn settled(&self, garment: Garment, shown: Model) -> Self {
        let model = Arc::new(shown);
        Self {
            source: Some(PropSource::Garment(garment)),
            model,
            ..self.clone()
        }
    }

    pub fn garment_source(&self) -> Option<&Garment> {
        self.source.as_ref()?.garment()
    }

    fn new(kind: PropKind, name: String, model: Arc<Model>, source: Option<PropSource>) -> Self {
        let display = model
            .extensions
            .get::<Pmx>()
            .map(BoneDisplay::from_pmx)
            .unwrap_or_default();
        Self {
            id: PropId::fresh(),
            kind,
            name,
            source,
            faces: Arc::new(Faces::from_model(&model)),
            display: Arc::new(display),
            wardrobe: Arc::new(Wardrobe::from_model(&model)),
            model,
            motion: PropMotion::default(),
            take: Arc::default(),
            rest: None,
        }
    }

    pub fn rebuilt(&self, builtin: BuiltinModel) -> Self {
        let model = Arc::new(builtin.model());
        Self {
            source: Some(PropSource::Builtin(builtin)),
            faces: Arc::new(Faces::from_model(&model)),
            wardrobe: Arc::new(Wardrobe::from_model(&model)),
            model,
            ..self.clone()
        }
    }

    pub fn model_file(&self) -> Option<&ModelFile> {
        self.source.as_ref()?.file()
    }

    pub fn builtin_model(&self) -> Option<&BuiltinModel> {
        self.source.as_ref()?.builtin()
    }

    pub fn bone_names(&self) -> impl Iterator<Item = &str> {
        let named = self.model.nodes.iter().filter(|node| !node.name.is_empty());
        let several = named.clone().nth(1).is_some();
        named
            .filter(move |_| several)
            .map(|node| node.name.as_str())
    }

    pub fn performer(&self) -> Performer<'_> {
        Performer {
            body: None,
            physique: None,
            faces: &self.faces,
        }
    }

    pub fn last_key(&self) -> u32 {
        self.motion.last_frame().max(self.take.last_frame())
    }

    pub fn is_still(&self) -> bool {
        self.motion.tracks().is_empty() && self.motion.anchors().is_empty() && self.take.is_still()
    }

    pub fn role(&self) -> PropRole {
        match self.kind {
            PropKind::Stage => PropRole::Stage,
            PropKind::Accessory | PropKind::Camera => PropRole::Item(self.id),
        }
    }

    pub fn material_class(&self, material: u32) -> Option<&'static str> {
        crate::material::material_class(&self.model, material)
    }
}

impl PartialEq for Prop {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.kind == other.kind
            && self.name == other.name
            && self.source == other.source
            && Arc::ptr_eq(&self.model, &other.model)
            && self.motion == other.motion
            && self.take == other.take
    }
}

impl Keyed for Prop {
    fn every_key(&self) -> Vec<Key> {
        let mut keys = self.motion.every_key();
        keys.extend(self.take.every_key());
        keys
    }

    fn gather_keys(&self, ids: &FxHashSet<KeyId>) -> Vec<Key> {
        let mut keys = self.motion.gather_keys(ids);
        keys.extend(self.take.gather_keys(ids));
        keys
    }

    fn remove_keys(&mut self, ids: &FxHashSet<KeyId>) {
        self.motion.remove_keys(ids);
        self.take.remove_keys(ids);
    }

    fn insert_keys(&mut self, keys: &[Key]) {
        self.motion.insert_keys(keys);
        self.take.insert_keys(keys);
    }
}

impl Sheets for Prop {
    fn sheet(&self) -> Sheet {
        Sheet::prop_with_take(
            &self.motion,
            self.kind,
            &self.display,
            &self.faces,
            &self.take,
        )
    }
}

#[derive(Clone, Debug)]
pub struct PropTrack {
    pub prop: Arc<Prop>,
    pub sheet: Arc<Sheet>,
    pub playback: Option<Arc<TakePlayback>>,
}

impl PropTrack {
    pub fn new(prop: Arc<Prop>) -> Self {
        let playback = playback_of(&prop);
        Self {
            sheet: Arc::new(prop.sheet()),
            prop,
            playback,
        }
    }

    pub fn revised(&self, prop: Arc<Prop>) -> Self {
        let playback = match Arc::ptr_eq(&self.prop.take, &prop.take)
            && Arc::ptr_eq(&self.prop.model, &prop.model)
        {
            true => self.playback.clone(),
            false => playback_of(&prop),
        };
        Self {
            sheet: Arc::new(prop.sheet()),
            prop,
            playback,
        }
    }
}

fn playback_of(prop: &Prop) -> Option<Arc<TakePlayback>> {
    (!prop.take.is_still()).then(|| {
        Arc::new(TakePlayback::bind(
            &prop.model,
            &prop.take,
            prop.performer(),
            &Eye::default(),
        ))
    })
}
