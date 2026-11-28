//! In-memory virtual file system backing [`crate::api::typst_compiler::TypstCompiler`].
//! Kept outside `crate::api` so flutter_rust_bridge does not expose it to Dart.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use anyhow::{anyhow, Result};
use typst_as_lib::file_resolver::FileResolver;
use typst_library::diag::{FileError, FileResult};
use typst_library::foundations::Bytes;
use typst_syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};

/// In-memory virtual file system shared between the compiler and its engine.
#[derive(Default)]
pub(crate) struct VirtualFiles {
    pub(crate) sources: HashMap<FileId, Source>,
    pub(crate) binaries: HashMap<FileId, Bytes>,
}

impl VirtualFiles {
    pub(crate) fn insert(&mut self, id: FileId, path: &str, data: Vec<u8>) -> Result<()> {
        // `.typ` files go through the *source* resolver so `#include`/`#import`
        // find them; everything else (images, data) is binary.
        if path.ends_with(".typ") {
            let text = String::from_utf8(data)
                .map_err(|_| anyhow!("Extra file {path:?} is not valid UTF-8"))?;
            self.set_source(id, text);
        } else {
            self.sources.remove(&id);
            self.binaries.insert(id, Bytes::new(data));
        }
        Ok(())
    }

    /// Updates a source in place, so Typst can reparse incrementally.
    pub(crate) fn set_source(&mut self, id: FileId, text: String) {
        self.binaries.remove(&id);
        match self.sources.get_mut(&id) {
            Some(source) if source.text() == text => {}
            Some(source) => {
                source.replace(&text);
            }
            None => {
                self.sources.insert(id, Source::new(id, text));
            }
        }
    }
}

pub(crate) struct SharedResolver(pub(crate) Arc<RwLock<VirtualFiles>>);

impl FileResolver for SharedResolver {
    fn resolve_binary(&self, id: FileId) -> FileResult<Cow<'_, Bytes>> {
        let vfs = self.0.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(bytes) = vfs.binaries.get(&id) {
            return Ok(Cow::Owned(bytes.clone())); // cheap: Arc-backed
        }
        // Allow `read("file.typ")` on sources too.
        vfs.sources
            .get(&id)
            .map(|s| Cow::Owned(Bytes::from_string(s.text().to_owned())))
            .ok_or_else(|| not_found(id))
    }

    fn resolve_source(&self, id: FileId) -> FileResult<Cow<'_, Source>> {
        let vfs = self.0.read().unwrap_or_else(PoisonError::into_inner);
        vfs.sources
            .get(&id)
            .cloned() // cheap: Arc-backed
            .map(Cow::Owned)
            .ok_or_else(|| not_found(id))
    }
}

fn not_found(id: FileId) -> FileError {
    FileError::NotFound(id.vpath().get_without_slash().into())
}

/// Validates a virtual path (typst-as-lib would panic on an invalid one).
pub(crate) fn file_id(path: &str) -> Result<FileId> {
    let vpath =
        VirtualPath::new(path).map_err(|e| anyhow!("Invalid extra file path {path:?}: {e:?}"))?;
    Ok(RootedPath::new(VirtualRoot::Project, vpath).intern())
}
