import 'dart:io';

import 'package:flutter/services.dart';
import 'extra_file_source.dart';
import 'font_source.dart';
import 'rust/frb_generated.dart';
import 'typst_compiler.dart';

import 'rust/api/typst_compiler.dart' as rust;

/// One-shot compilation helpers.
///
/// For repeated compilations (e.g. live preview), use [TypstCompiler], which
/// keeps fonts and Typst's incremental cache between calls.
class TypstFlutter {
  TypstFlutter._();

  /// Initializes the Rust library.
  /// This must be called before using any other method in [TypstFlutter].
  static Future<void> init() async {
    await RustLib.init();
  }

  static Future<Uint8List> _compile({
    required String template,
    Map<String, String>? inputs,
    List<FontSource> fonts = const [],
    List<ExtraFileSource> extraFiles = const [],
  }) async {
    final (loadedFonts, loadedExtras) = await (
      loadFonts(fonts),
      loadExtraFiles(extraFiles),
    ).wait;

    final result = await rust.compile(
      template: template,
      inputs: inputs,
      fonts: loadedFonts,
      extraFiles: loadedExtras,
    );
    return takePdf(result);
  }

  /// Compiles a Typst template from a string.
  ///
  /// [template]   — content of the .typ file as a string
  /// [inputs]     — exposed to the template as `sys.inputs`
  /// [fonts]      — list of [FontSource] containing fonts (.ttf/.otf)
  /// [extraFiles] — list of [ExtraFileSource] for extra files referenced in the template
  static Future<Uint8List> compileString({
    required String template,
    Map<String, String>? inputs,
    List<FontSource> fonts = const [],
    List<ExtraFileSource> extraFiles = const [],
  }) => _compile(
    template: template,
    inputs: inputs,
    fonts: fonts,
    extraFiles: extraFiles,
  );

  /// Compiles a Typst template from a Flutter asset.
  ///
  /// [assetPath]  — path to the .typ file in the Flutter assets
  /// [inputs]     — exposed to the template as `sys.inputs`
  /// [fonts]      — list of [FontSource] containing fonts (.ttf/.otf)
  /// [extraFiles] — list of [ExtraFileSource] for extra files referenced in the template
  static Future<Uint8List> compileAsset({
    required String assetPath,
    Map<String, String>? inputs,
    List<FontSource> fonts = const [],
    List<ExtraFileSource> extraFiles = const [],
  }) async {
    final template = await rootBundle.loadString(assetPath);
    return _compile(
      template: template,
      inputs: inputs,
      fonts: fonts,
      extraFiles: extraFiles,
    );
  }

  /// Compiles a Typst template from a [File].
  ///
  /// [file]       — the .typ [File] to compile
  /// [inputs]     — exposed to the template as `sys.inputs`
  /// [fonts]      — list of [FontSource] containing fonts (.ttf/.otf)
  /// [extraFiles] — list of [ExtraFileSource] for extra files referenced in the template
  static Future<Uint8List> compileFile({
    required File file,
    Map<String, String>? inputs,
    List<FontSource> fonts = const [],
    List<ExtraFileSource> extraFiles = const [],
  }) async {
    final template = await file.readAsString();
    return _compile(
      template: template,
      inputs: inputs,
      fonts: fonts,
      extraFiles: extraFiles,
    );
  }
}
