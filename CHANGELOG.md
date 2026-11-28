## 0.2.0

### Added
* `TypstCompiler`: persistent, reusable compiler. Fonts are parsed once, extra
  files stay registered and Typst's incremental cache is kept between
  compilations (~4x faster recompiles). Supports `setFiles`, `removeFile`,
  `clearFiles` and `dispose`.

### Fixed
* Only the last font passed in `fonts` was registered.
* `.typ` files passed in `extraFiles` could not be used with `#include`/`#import`.
* An invalid extra file path crashed the native side instead of returning an error.
* Assets were read without respecting the `ByteData` offset/length.
* File names were derived with `split('/')`, which broke on Windows.
* Compile errors and warnings are now human-readable instead of debug dumps.

### Changed
* Typst 0.14 → 0.15 (typst-as-lib 0.18).
* flutter_rust_bridge 2.11.1 → 2.13.0.
* Release builds use LTO, a single codegen unit and stripped symbols.
* Removed unused dependencies (`rustc-hash`, `serde_json`,
  `plugin_platform_interface`, `ffi`, `ffigen`).

## 0.0.1

* TODO: Describe initial release.
