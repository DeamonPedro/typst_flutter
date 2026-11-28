import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'extra_file_source.dart';
import 'font_source.dart';
import 'rust/api/typst_compiler.dart' as rust;

/// A reusable Typst compiler.
///
/// Fonts are loaded and parsed once, extra files stay registered between
/// compilations and Typst's incremental cache is kept alive, so recompiling
/// (e.g. for a live preview) is much faster than the one-shot
/// [TypstFlutter.compileString].
///
/// Compilations on the same instance are serialized. Call [dispose] when the
/// compiler is no longer needed to free the native memory right away.
///
/// ```dart
/// final compiler = await TypstCompiler.create(
///   fonts: [FontSource.asset('assets/fonts/Roboto-Regular.ttf')],
///   files: [ExtraFileSource.asset('assets/images/logo.png')],
/// );
/// final pdf = await compiler.compileString(template: '= Hello');
/// ```
class TypstCompiler {
  TypstCompiler._(this._inner);

  final rust.TypstCompiler _inner;

  /// Creates a compiler with the given [fonts] and initial extra [files].
  ///
  /// [TypstFlutter.init] must have been called before.
  static Future<TypstCompiler> create({
    List<FontSource> fonts = const [],
    List<ExtraFileSource> files = const [],
  }) async {
    final inner = await rust.TypstCompiler.create(
      fonts: await loadFonts(fonts),
    );
    final compiler = TypstCompiler._(inner);
    if (files.isNotEmpty) {
      try {
        await compiler.setFiles(files);
      } catch (_) {
        compiler.dispose();
        rethrow;
      }
    }
    return compiler;
  }

  /// Adds or replaces extra files (images, data, `.typ` includes).
  Future<void> setFiles(List<ExtraFileSource> files) async =>
      _inner.setFiles(files: await loadExtraFiles(files));

  /// Removes the extra file registered at [path].
  /// Returns `false` if no file was registered there.
  Future<bool> removeFile(String path) => _inner.removeFile(path: path);

  /// Removes all extra files.
  Future<void> clearFiles() => _inner.clearFiles();

  /// Compiles a Typst template from a string.
  ///
  /// [inputs] are exposed to the template as `sys.inputs`.
  Future<Uint8List> compileString({
    required String template,
    Map<String, String>? inputs,
  }) async {
    final result = await _inner.compile(template: template, inputs: inputs);
    return takePdf(result);
  }

  /// Compiles a Typst template from a Flutter asset.
  Future<Uint8List> compileAsset({
    required String assetPath,
    Map<String, String>? inputs,
  }) async => compileString(
    template: await rootBundle.loadString(assetPath),
    inputs: inputs,
  );

  /// Compiles a Typst template from a [File].
  Future<Uint8List> compileFile({
    required File file,
    Map<String, String>? inputs,
  }) async =>
      compileString(template: await file.readAsString(), inputs: inputs);

  /// Frees the native compiler. The instance must not be used afterwards.
  void dispose() => _inner.dispose();

  /// Whether [dispose] has been called.
  bool get isDisposed => _inner.isDisposed;
}

/// Loads all [fonts] concurrently.
Future<List<Uint8List>> loadFonts(List<FontSource> fonts) =>
    Future.wait(fonts.map((f) => f.load()));

/// Loads all [files] concurrently.
Future<List<rust.TypstFileInput>> loadExtraFiles(List<ExtraFileSource> files) =>
    Future.wait(
      files.map(
        (f) async =>
            rust.TypstFileInput(path: f.path, data: await f.loadBytes()),
      ),
    );

/// Logs warnings and returns the PDF bytes.
Uint8List takePdf(rust.CompileResult result) {
  for (final w in result.warnings) {
    debugPrint('[typst] $w');
  }
  return result.pdfBytes;
}
