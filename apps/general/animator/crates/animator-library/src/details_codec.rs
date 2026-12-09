use std::sync::Arc;

use rikka_file_format::{Codec, DecodeError, Reader, Writer};
use rikka_model::ImageId;
use rikka_model::vrm::{
    AvatarPermission, CommercialUsage, CreditNotation, LegacyLicense, LegacyUser, LicenseName,
    Meta, Modification, VrmVersion,
};

use crate::details::{
    Clip, Details, DocumentKind, Embedded, ModelDetails, MotionDetails, SoundDetails, VrmDetails,
};

const MALFORMED: DecodeError = DecodeError::Malformed("unknown value in the details cache");

impl Codec for Details {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        match self {
            Details::Pending => out.tag(0),
            Details::Model(model) => {
                out.tag(1);
                out.put(&**model);
            }
            Details::Motion(motion) => {
                out.tag(2);
                out.put(&**motion);
            }
            Details::Sound(sound) => {
                out.tag(3);
                out.put(&**sound);
            }
            Details::Unreadable(reason) => {
                out.tag(4);
                out.str(reason);
            }
        }
    }

    fn decode(input: &mut Reader<'_>) -> Result<Details, DecodeError> {
        Ok(match input.tag()? {
            0 => Details::Pending,
            1 => Details::Model(Box::new(input.get()?)),
            2 => Details::Motion(Box::new(input.get()?)),
            3 => Details::Sound(Box::new(input.get()?)),
            4 => Details::Unreadable(Arc::from(input.str()?)),
            _ => return Err(MALFORMED),
        })
    }
}

impl Codec for ModelDetails {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        out.put(&self.title);
        out.put(&self.author);
        out.put(&self.comment);
        out.put(&self.vertices);
        out.put(&self.materials);
        out.put(&self.meshes);
        out.put(&self.clips);
        out.put(&self.vrm);
        out.put(&self.embedded);
    }

    fn decode(input: &mut Reader<'_>) -> Result<ModelDetails, DecodeError> {
        Ok(ModelDetails {
            title: input.get()?,
            author: input.get()?,
            comment: input.get()?,
            vertices: input.get()?,
            materials: input.get()?,
            meshes: input.get()?,
            clips: input.get()?,
            vrm: input.get()?,
            embedded: input.get()?,
        })
    }
}

impl Codec for MotionDetails {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        out.put(&self.seconds);
        out.put(&self.frames);
        out.put(&self.body);
        out.put(&self.morphs);
        out.put(&self.camera);
        out.put(&self.target);
        out.put(&self.clips);
        out.put(&self.document);
    }

    fn decode(input: &mut Reader<'_>) -> Result<MotionDetails, DecodeError> {
        Ok(MotionDetails {
            seconds: input.get()?,
            frames: input.get()?,
            body: input.get()?,
            morphs: input.get()?,
            camera: input.get()?,
            target: input.get()?,
            clips: input.get()?,
            document: input.get()?,
        })
    }
}

impl Codec for SoundDetails {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        out.put(&self.seconds);
        out.put(&self.title);
        out.put(&self.artist);
        out.put(&self.album);
        out.put(&self.cover);
    }

    fn decode(input: &mut Reader<'_>) -> Result<SoundDetails, DecodeError> {
        Ok(SoundDetails {
            seconds: input.get()?,
            title: input.get()?,
            artist: input.get()?,
            album: input.get()?,
            cover: input.get()?,
        })
    }
}

impl Codec for Clip {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        out.put(&self.name);
        out.put(&self.seconds);
    }

    fn decode(input: &mut Reader<'_>) -> Result<Clip, DecodeError> {
        Ok(Clip {
            name: input.get()?,
            seconds: input.get()?,
        })
    }
}

impl Codec for DocumentKind {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        out.tag(match self {
            DocumentKind::Figure => 0,
            DocumentKind::Camera => 1,
            DocumentKind::Look => 2,
            DocumentKind::Fluid => 3,
            DocumentKind::Wind => 4,
            DocumentKind::Stage => 5,
            DocumentKind::Accessory => 6,
            DocumentKind::Sound => 7,
        });
    }

    fn decode(input: &mut Reader<'_>) -> Result<DocumentKind, DecodeError> {
        Ok(match input.tag()? {
            0 => DocumentKind::Figure,
            1 => DocumentKind::Camera,
            2 => DocumentKind::Look,
            3 => DocumentKind::Fluid,
            4 => DocumentKind::Wind,
            5 => DocumentKind::Stage,
            6 => DocumentKind::Accessory,
            7 => DocumentKind::Sound,
            _ => return Err(MALFORMED),
        })
    }
}

impl Codec for Embedded {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        match *self {
            Embedded::Range { offset, length } => {
                out.tag(0);
                out.put(&offset);
                out.put(&length);
            }
            Embedded::Cover => out.tag(1),
        }
    }

    fn decode(input: &mut Reader<'_>) -> Result<Embedded, DecodeError> {
        Ok(match input.tag()? {
            0 => Embedded::Range {
                offset: input.get()?,
                length: input.get()?,
            },
            1 => Embedded::Cover,
            _ => return Err(MALFORMED),
        })
    }
}

impl Codec for VrmDetails {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        out.str(self.version.as_str());
        put_meta(out, &self.meta);
        match &self.legacy {
            None => out.tag(0),
            Some(legacy) => {
                out.tag(1);
                put_legacy(out, legacy);
            }
        }
    }

    fn decode(input: &mut Reader<'_>) -> Result<VrmDetails, DecodeError> {
        let version = match input.str()? {
            text if text == VrmVersion::Legacy.as_str() => VrmVersion::Legacy,
            text if text == VrmVersion::V1.as_str() => VrmVersion::V1,
            _ => return Err(MALFORMED),
        };
        let meta = get_meta(input)?;
        let legacy = match input.tag()? {
            0 => None,
            1 => Some(get_legacy(input)?),
            _ => return Err(MALFORMED),
        };
        Ok(VrmDetails {
            version,
            meta,
            legacy,
        })
    }
}

fn put_meta(out: &mut Writer<'_>, meta: &Meta) {
    out.put(&meta.name);
    out.put(&meta.version);
    out.put(&meta.authors);
    out.put(&meta.copyright);
    out.put(&meta.contact);
    out.put(&meta.references);
    out.put(&meta.third_party_licenses);
    out.put(&meta.thumbnail.map(ImageId::number));
    out.put(&meta.license_url);
    out.put(&meta.other_license_url);
    out.str(meta.avatar_permission.name());
    out.str(meta.commercial_usage.name());
    out.str(meta.credit_notation.name());
    out.str(meta.modification.name());
    out.put(&meta.allow_redistribution);
    out.put(&meta.allow_excessively_violent_usage);
    out.put(&meta.allow_excessively_sexual_usage);
    out.put(&meta.allow_political_or_religious_usage);
    out.put(&meta.allow_antisocial_or_hate_usage);
}

fn get_meta(input: &mut Reader<'_>) -> Result<Meta, DecodeError> {
    Ok(Meta {
        name: input.get()?,
        version: input.get()?,
        authors: input.get()?,
        copyright: input.get()?,
        contact: input.get()?,
        references: input.get()?,
        third_party_licenses: input.get()?,
        thumbnail: input.get::<Option<u32>>()?.map(ImageId),
        license_url: input.get()?,
        other_license_url: input.get()?,
        avatar_permission: named(input, AvatarPermission::from_name)?,
        commercial_usage: named(input, CommercialUsage::from_name)?,
        credit_notation: named(input, CreditNotation::from_name)?,
        modification: named(input, Modification::from_name)?,
        allow_redistribution: input.get()?,
        allow_excessively_violent_usage: input.get()?,
        allow_excessively_sexual_usage: input.get()?,
        allow_political_or_religious_usage: input.get()?,
        allow_antisocial_or_hate_usage: input.get()?,
    })
}

fn put_legacy(out: &mut Writer<'_>, legacy: &LegacyLicense) {
    out.str(legacy.allowed_user.name());
    out.put(&legacy.violent_usage);
    out.put(&legacy.sexual_usage);
    out.put(&legacy.commercial_usage);
    out.put(&legacy.other_permission_url);
    out.str(legacy.license.name());
    out.put(&legacy.other_license_url);
}

fn get_legacy(input: &mut Reader<'_>) -> Result<LegacyLicense, DecodeError> {
    Ok(LegacyLicense {
        allowed_user: named(input, LegacyUser::from_name)?,
        violent_usage: input.get()?,
        sexual_usage: input.get()?,
        commercial_usage: input.get()?,
        other_permission_url: input.get()?,
        license: named(input, LicenseName::from_name)?,
        other_license_url: input.get()?,
    })
}

fn named<T>(input: &mut Reader<'_>, parse: fn(&str) -> Option<T>) -> Result<T, DecodeError> {
    parse(input.str()?).ok_or(MALFORMED)
}
