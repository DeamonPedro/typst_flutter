use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use anyhow::{anyhow, Result};
use flutter_rust_bridge::frb;
use typst_as_lib::{TypstEngine, TypstTemplateCollection};
use typst_layout::PagedDocument;
use typst_library::diag::SourceDiagnostic;
use typst_library::foundations::{Dict, IntoValue, Str};
use typst_pdf::PdfOptions;
use typst_syntax::FileId;

use crate::vfs::{file_id, SharedResolver, VirtualFiles};

// ── Types ──────────────────────────────────────────────────────────────────

/// Extra file (image, .typ include) for the compiler.
/// `path` is the virtual path used in the template (e.g. "logo.png")
pub struct TypstFileInput {
    pub path: String,
    pub data: Vec<u8>,
}

/// Result of a successful compilation.
pub struct CompileResult {
    /// Generated PDF bytes — ready to save or display.
    pub pdf_bytes: Vec<u8>,
    /// Non-fatal warnings emitted by the Typst compiler.
    pub warnings: Vec<String>,
}

/// Virtual path of the main template. Reserved: extra files may not use it.
const MAIN_PATH: &str = "__typst_flutter_main__.typ";

/// How many compilations an unused memoized result survives in the cache
/// (same value the Typst CLI uses in watch mode).
const CACHE_MAX_AGE: usize = 10;

// ── Persistent compiler ────────────────────────────────────────────────────

/// A reusable Typst compiler.
///
/// Fonts are parsed once at creation, extra files stay registered between
/// compilations, and Typst's incremental cache is kept alive, so recompiling
/// (e.g. a live preview) is much faster than calling the one-shot [`compile`].
#[frb(opaque)]
pub struct TypstCompiler {
    engine: TypstEngine<TypstTemplateCollection>,
    files: Arc<RwLock<VirtualFiles>>,
    main_id: FileId,
    /// Serializes compilations and file updates: the main source is swapped
    /// in place, so two compilations must not interleave.
    lock: Mutex<()>,
}

impl TypstCompiler {
    /// Creates a compiler with the given fonts (.ttf/.otf/.ttc bytes).
    pub fn create(fonts: Vec<Vec<u8>>) -> Result<TypstCompiler> {
        let files = Arc::new(RwLock::new(VirtualFiles::default()));
        let engine = TypstEngine::builder()
            .fonts(fonts)
            .add_file_resolver(SharedResolver(files.clone()))
            // Eviction is handled by us, after PDF export.
            .comemo_evict_max_age(None)
            .build();

        Ok(TypstCompiler {
            engine,
            files,
            main_id: file_id(MAIN_PATH)?,
            lock: Mutex::new(()),
        })
    }

    /// Adds or replaces extra files (images, data, `.typ` includes).
    pub fn set_files(&self, files: Vec<TypstFileInput>) -> Result<()> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut vfs = self.files.write().unwrap_or_else(PoisonError::into_inner);
        for f in files {
            let id = file_id(&f.path)?;
            if id == self.main_id {
                return Err(anyhow!("{MAIN_PATH:?} is a reserved path"));
            }
            vfs.insert(id, &f.path, f.data)?;
        }
        Ok(())
    }

    /// Removes an extra file. Returns `false` if it was not registered.
    pub fn remove_file(&self, path: String) -> Result<bool> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let id = file_id(&path)?;
        let mut vfs = self.files.write().unwrap_or_else(PoisonError::into_inner);
        let removed_source = vfs.sources.remove(&id).is_some();
        let removed_binary = vfs.binaries.remove(&id).is_some();
        Ok(removed_source || removed_binary)
    }

    /// Removes all extra files.
    pub fn clear_files(&self) {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut vfs = self.files.write().unwrap_or_else(PoisonError::into_inner);
        vfs.sources.retain(|id, _| *id == self.main_id);
        vfs.binaries.clear();
    }

    /// Compiles `template` to PDF. `inputs` are exposed as `sys.inputs`.
    pub fn compile(
        &self,
        template: String,
        inputs: Option<HashMap<String, String>>,
    ) -> Result<CompileResult> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let result = self.compile_locked(template, inputs);
        comemo::evict(CACHE_MAX_AGE);
        result
    }

    fn compile_locked(
        &self,
        template: String,
        inputs: Option<HashMap<String, String>>,
    ) -> Result<CompileResult> {
        self.files
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .set_source(self.main_id, template);

        let result = match inputs {
            Some(inputs) => {
                let dict: Dict = inputs
                    .into_iter()
                    .map(|(k, v)| (Str::from(k), v.into_value()))
                    .collect();
                self.engine.compile_with_input(self.main_id, dict)
            }
            None => self.engine.compile(self.main_id),
        };

        let warnings = result.warnings.iter().map(format_diagnostic).collect();

        let doc: PagedDocument = result
            .output
            .map_err(|err| anyhow!("Typst compile error:\n{err}"))?;

        let pdf_bytes = typst_pdf::pdf(&doc, &PdfOptions::default()).map_err(|errs| {
            let msg = errs
                .iter()
                .map(format_diagnostic)
                .collect::<Vec<_>>()
                .join("\n");
            anyhow!("PDF export error:\n{msg}")
        })?;

        Ok(CompileResult {
            pdf_bytes,
            warnings,
        })
    }
}

// ── One-shot API ───────────────────────────────────────────────────────────

/// Compiles a Typst template and returns the PDF bytes.
///
/// Convenience for a single compilation; prefer [`TypstCompiler`] when
/// compiling repeatedly with the same fonts.
///
/// - `template`   : main .typ file content (UTF-8)
/// - `inputs`     : data injected as sys.inputs (HashMap -> Dict)
/// - `fonts`      : additional font bytes (.ttf/.otf)
/// - `extra_files`: extra files (images, sub-templates)
#[frb]
pub fn compile(
    template: String,
    inputs: Option<HashMap<String, String>>,
    fonts: Vec<Vec<u8>>,
    extra_files: Vec<TypstFileInput>,
) -> Result<CompileResult> {
    let compiler = TypstCompiler::create(fonts)?;
    compiler.set_files(extra_files)?;
    compiler.compile(template, inputs)
}

// ── Internals ──────────────────────────────────────────────────────────────

/// Human-readable rendering of a diagnostic (message + hints), instead of the
/// verbose `Debug` output.
fn format_diagnostic(diag: &SourceDiagnostic) -> String {
    let mut out = diag.message.to_string();
    for hint in &diag.hints {
        out.push_str("\n  hint: ");
        out.push_str(&hint.v);
    }
    out
}

// ── Tests ──────────────────────────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const ROBOTO: &[u8] = include_bytes!("../../../example/assets/fonts/Roboto-Regular.ttf");

    #[test]
    fn test_compile_simple_returns_pdf() {
        let result = compile("= Hello".to_string(), None, vec![], vec![]).unwrap();

        assert_eq!(&result.pdf_bytes[..4], b"%PDF");
    }

    #[test]
    fn test_compile_with_dict_input() {
        let template = r#"
#import sys: inputs
= #inputs.at("titulo", default: "")
"#
        .to_string();

        let inputs = HashMap::from([("titulo".to_string(), "Test".to_string())]);

        let result = compile(template, Some(inputs), vec![], vec![]).unwrap();

        assert_eq!(&result.pdf_bytes[..4], b"%PDF");
    }

    #[test]
    fn test_invalid_template_returns_error() {
        let result = compile("#funcao_inexistente()".to_string(), None, vec![], vec![]);

        let err = result.err().expect("should fail").to_string();
        assert!(err.contains("unknown variable"), "unexpected error: {err}");
    }

    #[test]
    fn test_all_fonts_are_registered() {
        // Regression: fonts used to be registered one-by-one, and each call
        // replaced the previous list, so only the last font was kept.
        let template = r#"#set text(font: "Roboto", fallback: false)
Hello"#
            .to_string();

        let result = compile(
            template,
            None,
            vec![ROBOTO.to_vec(), b"not a font".to_vec()],
            vec![],
        )
        .unwrap();

        assert!(
            result.warnings.is_empty(),
            "unexpected warnings: {:?}",
            result.warnings
        );
    }

    #[test]
    fn test_extra_files_are_resolved() {
        let template = r#"#include "part.typ""#.to_string();
        let extra = vec![TypstFileInput {
            path: "part.typ".into(),
            data: b"= Included".to_vec(),
        }];

        let result = compile(template, None, vec![], extra).unwrap();

        assert_eq!(&result.pdf_bytes[..4], b"%PDF");
    }

    #[test]
    fn test_invalid_extra_file_path_returns_error() {
        let extra = vec![TypstFileInput {
            path: "../escape.typ".into(),
            data: vec![],
        }];

        assert!(compile("= A".to_string(), None, vec![], extra).is_err());
    }

    #[test]
    fn test_reserved_main_path_is_rejected() {
        let compiler = TypstCompiler::create(vec![]).unwrap();
        let files = vec![TypstFileInput {
            path: MAIN_PATH.into(),
            data: vec![],
        }];

        assert!(compiler.set_files(files).is_err());
    }

    #[test]
    fn test_larger_content_produces_larger_pdf() {
        let small = compile("= A".to_string(), None, vec![], vec![]).unwrap();

        let large_template = (0..30)
            .map(|i| format!("== Section {i}\n\n{}\n", "Lorem ipsum ".repeat(20)))
            .collect::<Vec<_>>()
            .join("\n");

        let large = compile(large_template, None, vec![], vec![]).unwrap();

        assert!(large.pdf_bytes.len() > small.pdf_bytes.len());
    }

    #[test]
    fn test_persistent_compiler_reuses_state() {
        let compiler = TypstCompiler::create(vec![ROBOTO.to_vec()]).unwrap();
        compiler
            .set_files(vec![TypstFileInput {
                path: "part.typ".into(),
                data: b"Part v1".to_vec(),
            }])
            .unwrap();

        let template = r#"#set text(font: "Roboto", fallback: false)
#include "part.typ""#;

        // Same compiler, several compilations with a changing template.
        for i in 0..3 {
            let r = compiler
                .compile(format!("{template}\n= Run {i}"), None)
                .unwrap();
            assert_eq!(&r.pdf_bytes[..4], b"%PDF");
            assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        }

        // Replacing an extra file is picked up.
        compiler
            .set_files(vec![TypstFileInput {
                path: "part.typ".into(),
                data: b"Part v2".to_vec(),
            }])
            .unwrap();
        compiler.compile(template.to_string(), None).unwrap();

        // Removing it makes the include fail.
        assert!(compiler.remove_file("part.typ".into()).unwrap());
        let err = compiler
            .compile(template.to_string(), None)
            .err()
            .expect("should fail");
        assert!(err.to_string().contains("file not found"), "{err}");
    }

    #[test]
    fn test_warm_recompile_is_faster_than_one_shot() {
        let template: String = (0..40)
            .map(|i| format!("== Section {i}\n\n{}\n", "Lorem ipsum dolor ".repeat(30)))
            .collect();

        let start = std::time::Instant::now();
        compile(template.clone(), None, vec![ROBOTO.to_vec()], vec![]).unwrap();
        let one_shot = start.elapsed();

        let compiler = TypstCompiler::create(vec![ROBOTO.to_vec()]).unwrap();
        compiler.compile(template.clone(), None).unwrap(); // warm up
        let start = std::time::Instant::now();
        compiler.compile(format!("{template}\nEdit"), None).unwrap();
        let warm = start.elapsed();

        eprintln!("one-shot: {one_shot:?}, warm recompile: {warm:?}");
        assert!(warm < one_shot, "warm {warm:?} >= one-shot {one_shot:?}");
    }
}
