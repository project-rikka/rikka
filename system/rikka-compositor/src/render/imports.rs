use std::fmt;
use std::time::{Duration, Instant};

use rikka_compositor_surface::{Dmabuf, DmabufIdentity};
use rikka_compositor_types::Format;
use rikka_gpu::Ycbcr;
use rikka_renderer::{Renderer, TextureId};
use rustc_hash::FxHashMap;

use super::specs::with_client_spec;

const LINGER: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct DmabufKey {
    identity: DmabufIdentity,
    planes: [(u32, u32); 4],
    format: Format,
    size: (i32, i32),
}

#[derive(Debug)]
struct Import {
    ycbcr: Ycbcr,
    texture: TextureId,
    idle_since: Option<Instant>,
    orphaned: bool,
}

#[derive(Default)]
pub(crate) struct DmabufImports {
    imported: FxHashMap<DmabufKey, Vec<Import>>,
    next_expiry: Option<Instant>,
    changed: bool,
}

pub(crate) fn key_of(dmabuf: &Dmabuf) -> Option<DmabufKey> {
    let identity = dmabuf.identity()?;
    let mut planes = [(0, 0); 4];
    for (slot, plane) in planes.iter_mut().zip(dmabuf.planes()) {
        *slot = (plane.offset(), plane.stride());
    }
    let size = dmabuf.size();
    Some(DmabufKey {
        identity,
        planes,
        format: dmabuf.format(),
        size: (size.w, size.h),
    })
}

impl DmabufImports {
    pub(crate) fn texture(
        &mut self,
        dmabuf: &Dmabuf,
        ycbcr: Ycbcr,
        renderer: &mut Renderer,
    ) -> Option<TextureId> {
        let key = key_of(dmabuf)?;
        if let Some(import) = self
            .imported
            .get_mut(&key)
            .and_then(|imports| imports.iter_mut().find(|import| import.ycbcr == ycbcr))
        {
            self.changed |= import.idle_since.is_some() || import.orphaned;
            import.idle_since = None;
            import.orphaned = false;
            return Some(import.texture);
        }
        match with_client_spec(dmabuf, |spec| {
            renderer.textures().import_ycbcr_dmabuf(spec, ycbcr)
        }) {
            Ok(texture) => {
                self.imported.entry(key).or_default().push(Import {
                    ycbcr,
                    texture,
                    idle_since: None,
                    orphaned: false,
                });
                self.changed = true;
                Some(texture)
            }
            Err(error) => {
                tracing::debug!("cannot import {:?} dmabuf: {error}", dmabuf.format().fourcc);
                None
            }
        }
    }

    pub(crate) fn orphan(&mut self, gone: impl IntoIterator<Item = Dmabuf>) {
        for dmabuf in gone {
            let Some(imports) = key_of(&dmabuf).and_then(|key| self.imported.get_mut(&key)) else {
                continue;
            };
            for import in imports {
                import.orphaned = true;
            }
            self.changed = true;
        }
    }

    pub(crate) fn is_due(&self, now: Instant) -> bool {
        self.changed || self.next_expiry.is_some_and(|expiry| expiry <= now)
    }

    pub(crate) fn next_expiry(&self) -> Option<Instant> {
        self.next_expiry
    }

    pub(crate) fn expire(
        &mut self,
        mut in_use: impl FnMut(TextureId) -> bool,
        renderer: &mut Renderer,
        now: Instant,
    ) {
        self.changed = false;
        let mut next_expiry: Option<Instant> = None;
        self.imported.retain(|key, imports| {
            imports.retain_mut(|import| {
                if in_use(import.texture) {
                    import.idle_since = None;
                    return true;
                }
                let since = *import.idle_since.get_or_insert(now);
                if !import.orphaned && now.duration_since(since) < LINGER {
                    let expiry = since + LINGER;
                    next_expiry = Some(next_expiry.map_or(expiry, |next| next.min(expiry)));
                    return true;
                }
                tracing::trace!(
                    width = key.size.0,
                    height = key.size.1,
                    orphaned = import.orphaned,
                    "dmabuf import released"
                );
                renderer.textures().destroy(import.texture);
                false
            });
            !imports.is_empty()
        });
        self.next_expiry = next_expiry;
    }
}

impl fmt::Debug for DmabufImports {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DmabufImports")
            .field(
                "imported",
                &self.imported.values().map(Vec::len).sum::<usize>(),
            )
            .finish()
    }
}
