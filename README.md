# typst_flutter

A Flutter FFI plugin for compiling [Typst](https://typst.app/) templates to PDF.

## Features

- Compile Typst templates to PDF
- Pass dynamic data via `sys.inputs`
- Load fonts from Flutter assets
- Load template files from assets
- Persistent compiler with incremental cache for fast recompiles (live preview)
- Works on Linux, macOS and Windows

## Usage

```dart
import 'package:flutter/material.dart';
import 'package:typst_flutter/typst_flutter.dart';

void main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await TypstFlutter.init(); // Requires initialization before use

  final pdf = await TypstFlutter.compileString(
    template: '''
= Hello, #sys.inputs.at("name", default: "World")!

This is a Typst document compiled in Flutter.
''',
    inputs: {'name': 'Flutter'},
  );
  
  // pdf is a Uint8List containing the PDF bytes
}
```

### Loading from Assets

```dart
final pdf = await TypstFlutter.compileAsset(
  assetPath: 'assets/templates/my_template.typ',
  inputs: {'title': 'My Report'},
);
```

### Adding Custom Fonts & Extra Files

```dart
final pdf = await TypstFlutter.compileString(
  template: '''
#set text(font: "Roboto")
#image("logo.png")
= Hello World!
''',
  fonts: [FontSource.asset('assets/fonts/Roboto-Regular.ttf')],
  extraFiles: [ExtraFileSource.bytes("logo.png", imageBytes)],
);
```

### Recompiling Often (Persistent Compiler)

For repeated compilations, such as a live preview, create a `TypstCompiler` once and reuse it.
Fonts are parsed a single time, extra files stay registered and Typst's incremental cache is
kept between calls, so a recompile is several times faster than `TypstFlutter.compileString()`.

```dart
final compiler = await TypstCompiler.create(
  fonts: [FontSource.asset('assets/fonts/Roboto-Regular.ttf')],
  files: [ExtraFileSource.asset('assets/images/logo.png')],
);

final pdf = await compiler.compileString(
  template: '#image("logo.png")\n= #sys.inputs.at("title")',
  inputs: {'title': 'Draft 1'},
);

await compiler.setFiles([ExtraFileSource.bytes('data.json', jsonBytes)]);
await compiler.removeFile('logo.png');

compiler.dispose(); // when no longer needed
```

## API

### `TypstCompiler`

| Member | Description |
|--------|-------------|
| `TypstCompiler.create({fonts, files})` | Creates a reusable compiler |
| `compileString({template, inputs})` | Compiles a template string to PDF |
| `compileAsset({assetPath, inputs})` | Compiles a template from a Flutter asset |
| `compileFile({file, inputs})` | Compiles a template from a `File` |
| `setFiles(files)` / `removeFile(path)` / `clearFiles()` | Manage extra files (images, data, `.typ` includes) |
| `dispose()` | Frees the native compiler |

Compilations on the same instance are serialized.

### `TypstFlutter.compileString()`

| Parameter | Type | Description |
|-----------|------|-------------|
| `template` | `String` | Typst template content |
| `inputs` | `Map<String, String>?` | Data injected as `sys.inputs` |
| `fonts` | `List<FontSource>` | Custom fonts (e.g., `FontSource.asset(...)`) |
| `extraFiles` | `List<ExtraFileSource>` | Additional files like images or sub-templates |

Returns a `Future<Uint8List>` containing the PDF bytes.

### `TypstFlutter.compileAsset()`

Behaves identically to `compileString()`, but accepts an `assetPath` argument to load the Typst template directly from a Flutter asset.

### `TypstFlutter.compileFile()`

Behaves identically to `compileString()`, but accepts a `file` argument of type `File` (`dart:io`) to load the template directly from the file system.

## Example

See the `example/` directory for a complete demo app with:
- Live Typst editor
- PDF preview using pdfrx
- Asset loading demonstration
- Integration tests

## Requirements

- Flutter 3.x
- Rust toolchain (for building the plugin)

## Building

```bash
# Build debug
make build

# Run example
make run-example-linux
```

## License

MIT
