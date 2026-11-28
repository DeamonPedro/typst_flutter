import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:typst_flutter/typst_flutter.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await TypstFlutter.init();
  });
  // ── compile ───────────────────────────────────────────────────────────────

  group('TypstFlutter.compileString()', () {
    test('returns valid PDF with simple template', () async {
      final pdf = await TypstFlutter.compileString(template: '= Hello Typst!');

      expect(pdf, isNotEmpty);
      // Magic bytes %PDF
      expect(pdf.sublist(0, 4), equals([0x25, 0x50, 0x44, 0x46]));
    });

    test('accepts inputs map and injects as sys.inputs', () async {
      const template = '''
= #sys.inputs.at("title", default: "")
''';
      final pdf = await TypstFlutter.compileString(
        template: template,
        inputs: {'title': 'Test Report'},
      );

      expect(pdf, isNotEmpty);
      expect(pdf.sublist(0, 4), equals([0x25, 0x50, 0x44, 0x46]));
    });

    test('null inputs does not throw', () async {
      final pdf = await TypstFlutter.compileString(
        template: '= Fixed Title',
        inputs: null,
      );
      expect(pdf, isNotEmpty);
    });

    test('inputs with multiple keys works', () async {
      const template = '''
= #sys.inputs.at("name", default: "")

Author: #sys.inputs.at("author", default: "")
''';
      final pdf = await TypstFlutter.compileString(
        template: template,
        inputs: {'name': 'My Document', 'author': 'John'},
      );
      expect(pdf, isNotEmpty);
    });

    test('empty fonts does not throw', () async {
      final pdf = await TypstFlutter.compileString(
        template: '= No extra fonts',
        fonts: [],
      );
      expect(pdf, isNotEmpty);
    });

    test('empty extraFiles does not throw', () async {
      final pdf = await TypstFlutter.compileString(
        template: '= No extra files',
        extraFiles: [],
      );
      expect(pdf, isNotEmpty);
    });

    test('invalid Typst template throws exception', () async {
      await expectLater(
        () => TypstFlutter.compileString(template: '#nonexistent_function()'),
        throwsException,
      );
    });

    test('larger template produces larger PDF', () async {
      final small = await TypstFlutter.compileString(template: '= A');
      final large = await TypstFlutter.compileString(
        template: List.generate(
          30,
          (i) => '== Section $i\n\n${'Paragraph text for section $i. ' * 10}\n',
        ).join('\n'),
      );

      expect(large.length, greaterThan(small.length));
    });
  });

  // ── compileAsset ───────────────────────────────────────────────────────────

  group('TypstFlutter.compileAsset()', () {
    test('throws exception for non-existent asset', () async {
      await expectLater(
        () => TypstFlutter.compileAsset(
          assetPath: 'assets/templates/does_not_exist.typ',
        ),
        throwsA(anything),
      );
    });

    test('compiles asset from templates folder', () async {
      final pdf = await TypstFlutter.compileAsset(
        assetPath: 'assets/templates/test.typ',
        inputs: {'author': 'Test Author', 'date': '2024-01-01'},
        fonts: const [],
      );
      expect(pdf, isNotEmpty);
      expect(pdf.sublist(0, 4), equals([0x25, 0x50, 0x44, 0x46]));
    });
  });

  // ── TypstCompiler (persistent) ────────────────────────────────────────────

  group('TypstCompiler', () {
    late TypstCompiler compiler;

    setUp(() async {
      compiler = await TypstCompiler.create(
        fonts: [FontSource.asset('assets/fonts/Roboto-Regular.ttf')],
        files: [
          ExtraFileSource.bytes(
            'part.typ',
            Uint8List.fromList(utf8.encode('Included part')),
          ),
        ],
      );
    });

    tearDown(() => compiler.dispose());

    test('compiles repeatedly with the same instance', () async {
      for (var i = 0; i < 3; i++) {
        final pdf = await compiler.compileString(
          template: '= Run #sys.inputs.at("i")\n#include "part.typ"',
          inputs: {'i': '$i'},
        );
        expect(pdf.sublist(0, 4), equals([0x25, 0x50, 0x44, 0x46]));
      }
    });

    test('removed files are no longer resolved', () async {
      expect(await compiler.removeFile('part.typ'), isTrue);
      await expectLater(
        compiler.compileString(template: '#include "part.typ"'),
        throwsA(anything),
      );
    });

    test('concurrent compilations all succeed', () async {
      final pdfs = await Future.wait([
        for (var i = 0; i < 4; i++)
          compiler.compileString(template: '= Doc $i'),
      ]);
      expect(pdfs, everyElement(isNotEmpty));
    });

    test('compiles asset templates', () async {
      final pdf = await compiler.compileAsset(
        assetPath: 'assets/templates/test.typ',
      );
      expect(pdf, isNotEmpty);
    });

    test('dispose frees the instance', () async {
      final c = await TypstCompiler.create();
      c.dispose();
      expect(c.isDisposed, isTrue);
    });
  });
}
