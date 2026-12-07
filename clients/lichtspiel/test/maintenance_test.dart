import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/maintenance.dart';
import 'package:lichtspiel/screens/settings.dart' show fmtDateTime;

/// Admin → Maintenance: the backups (backing up, restoring only after asking), the tools and what they
/// report, the optimized versions, the server log (its last 200 lines) and the reported problems.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

void main() {
  final api = Api('http://nas:8484', 't');

  /// Shows the page on [tab]; [answers] answers each "METHOD /path", [sent] gets each change.
  Future<void> show(WidgetTester tester, String tab, Map<String, Object> answers, List<String> sent, Future<void> Function() body) async {
    tester.view.physicalSize = const Size(1280, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      final key = '${r.method} ${r.url.path}';
      if (r.method != 'GET') sent.add('$key${r.body.isEmpty ? '' : ' ${r.body}'}');
      final a = answers[key];
      if (a is int) return _json({'error': 'kaputt'}, a);
      return _json(a ?? {});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: MaintenanceScreen(api: api)));
      await tester.pump();
      if (tab != 'Sicherungen') {
        await tester.tap(find.widgetWithText(Tab, tab));
        await tester.pumpAndSettle();
      }
      await tester.pump();
      await tester.pump();
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  Future<void> tapAndWait(WidgetTester tester, Finder f) async {
    await tester.tap(f);
    await tester.pumpAndSettle();
  }

  group('Backups', () {
    final backups = {'backups': [{'name': 'lichtspiel-2026-12-01.json.gz', 'time': 1796000000, 'size': 52e6}]};

    testWidgets('the last backup, the list, and "Back up now" says where it went', (tester) async {
      final sent = <String>[];
      await show(tester, 'Sicherungen', {
        'GET /api/settings': {'settings': {'maintenance_last': {'backup': 1796000000}}},
        'GET /api/maintenance/backups': backups,
        'POST /api/maintenance/backup': {'path': '/data/backups/neu.json.gz'},
      }, sent, () async {
        expect(find.text('Letzte Sicherung: ${fmtDateTime(1796000000)}'), findsOneWidget);
        expect(find.text('lichtspiel-2026-12-01.json.gz'), findsOneWidget);
        expect(find.text('${fmtDateTime(1796000000)} · 52 MB'), findsOneWidget);
        await tapAndWait(tester, find.text('Jetzt sichern'));
        expect(find.text('Gesichert: /data/backups/neu.json.gz'), findsOneWidget);
      });
      expect(sent, ['POST /api/maintenance/backup']);
    });

    testWidgets('none yet says so', (tester) async {
      await show(tester, 'Sicherungen', {'GET /api/settings': {'settings': {}}, 'GET /api/maintenance/backups': {'backups': []}}, [], () async {
        expect(find.text('Noch keine Sicherung.'), findsOneWidget);
        expect(find.text('Im Sicherungsordner liegen noch keine Sicherungen.'), findsOneWidget);
      });
    });

    testWidgets('restoring asks first, then sends the backup\'s name', (tester) async {
      final sent = <String>[];
      await show(tester, 'Sicherungen', {'GET /api/settings': {'settings': {}}, 'GET /api/maintenance/backups': backups}, sent, () async {
        await tapAndWait(tester, find.widgetWithText(TextButton, 'Wiederherstellen'));
        expect(find.byType(AlertDialog), findsOneWidget);
        await tapAndWait(tester, find.text('Abbrechen'));
        expect(sent, isEmpty);
        await tapAndWait(tester, find.widgetWithText(TextButton, 'Wiederherstellen'));
        await tapAndWait(tester, find.widgetWithText(FilledButton, 'Wiederherstellen'));
        expect(find.text('Sicherung wiederhergestellt'), findsOneWidget);
      });
      expect(sent, ['POST /api/maintenance/restore {"name":"lichtspiel-2026-12-01.json.gz"}']);
    });
  });

  group('Tools', () {
    testWidgets('shrinking and cleaning up say what they did', (tester) async {
      await show(tester, 'Werkzeuge', {
        'GET /api/optimized': {'items': []},
        'POST /api/maintenance/optimize': {'before': 3.4e9, 'after': 2.1e9},
        'POST /api/maintenance/cleanup': {'freed': 800e6, 'transcodes_kept': 2},
      }, [], () async {
        await tapAndWait(tester, find.text('Verkleinern'));
        expect(find.text('Verkleinert: 3.4 GB → 2.1 GB'), findsOneWidget);
        await tester.pump(const Duration(seconds: 5));
        await tester.pumpAndSettle();
        await tapAndWait(tester, find.widgetWithText(OutlinedButton, 'Aufräumen'));
        expect(find.text('800 MB frei – laufende Umwandlungen blieben'), findsOneWidget);
      });
    });

    testWidgets('theme music: started for how many shows, or nothing left to cut', (tester) async {
      for (final (answer, text) in [
        ({'started': true, 'shows': 4}, 'Die Titelmusik von 4 Serien wird geschnitten – eine Meldung kommt, wenn es fertig ist'),
        ({'started': false}, 'Jede Serie mit gefundenem Intro hat ihre Titelmusik schon'),
      ]) {
        await show(tester, 'Werkzeuge', {'GET /api/optimized': {'items': []}, 'POST /api/maintenance/themes': answer}, [], () async {
          await tapAndWait(tester, find.text('Jetzt schneiden'));
          expect(find.text(text), findsOneWidget);
        });
      }
    });

    testWidgets('the optimized versions: how many and how big, the first 30, and deleting them only after asking', (tester) async {
      final sent = <String>[];
      final items = [for (var i = 0; i < 32; i++) {'title': 'Titel $i', 'quality': '1080p', 'size': 1e9}];
      await show(tester, 'Werkzeuge', {'GET /api/optimized': {'items': items}, 'DELETE /api/optimized': {'removed': 32}}, sent, () async {
        expect(find.text('32 optimierte Version(en), 32.0 GB insgesamt.'), findsOneWidget);
        expect(find.text('Titel 29'), findsOneWidget);
        expect(find.text('Titel 30'), findsNothing);
        expect(find.text('… und 2 weitere'), findsOneWidget);
        await tapAndWait(tester, find.text('Alle optimierten Versionen löschen'));
        await tapAndWait(tester, find.text('Abbrechen'));
        expect(sent, isEmpty);
        await tapAndWait(tester, find.text('Alle optimierten Versionen löschen'));
        await tapAndWait(tester, find.widgetWithText(FilledButton, 'Löschen'));
        expect(find.text('32 optimierte Version(en) gelöscht'), findsOneWidget);
      });
      expect(sent, ['DELETE /api/optimized']);
    });

    testWidgets('nothing optimized says how to', (tester) async {
      await show(tester, 'Werkzeuge', {'GET /api/optimized': {'items': []}}, [], () async {
        expect(find.textContaining('Noch nichts optimiert.'), findsOneWidget);
        expect(find.text('Alle optimierten Versionen löschen'), findsNothing);
      });
    });
  });

  group('Server log', () {
    testWidgets('its last 200 lines, each with its time; a broken time shows as –', (tester) async {
      final lines = [for (var i = 0; i < 250; i++) {'t': 1796000000 + i, 'msg': 'Zeile $i'}];
      lines.last = {'t': 9e15, 'msg': 'kaputte Zeit'};
      await show(tester, 'Server-Protokoll', {'GET /api/log': {'lines': lines}}, [], () async {
        final text = tester.widget<SelectableText>(find.byType(SelectableText)).data!.split('\n');
        expect(text, hasLength(200));
        expect(text.first, '${fmtDateTime(1796000050)}  Zeile 50');
        expect(text.last, '–  kaputte Zeit');
      });
    });

    testWidgets('an empty log says so', (tester) async {
      await show(tester, 'Server-Protokoll', {'GET /api/log': {'lines': []}}, [], () async {
        expect(find.text('Bisher wurde nichts protokolliert.'), findsOneWidget);
      });
    });
  });

  group('Reported problems', () {
    final reports = {
      'reports': [
        {'id': 1, 'kind': 'audio', 'note': 'Kein Ton ab Minute 12', 'user': 'lizzie', 'at': 1796000000, 'item': {'type': 'episode', 'title': 'Pilot', 'grandparentTitle': 'Lost', 'parentIndex': 1, 'index': 2}},
        {'id': 2, 'kind': 'weird', 'resolved': true, 'at': 1796000000, 'item': {}},
      ],
    };

    testWidgets('each problem: what, the kind, the note, who and when; a resolved one can be reopened', (tester) async {
      final sent = <String>[];
      await show(tester, 'Gemeldete Probleme', {'GET /api/reports': reports}, sent, () async {
        expect(find.text('Lost · S1E2 Pilot'), findsOneWidget);
        expect(find.text('Problem mit dem Ton\nKein Ton ab Minute 12\nlizzie · ${fmtDateTime(1796000000)}'), findsOneWidget);
        expect(find.text('(entfernt)'), findsOneWidget);
        expect(find.text('weird\n– · ${fmtDateTime(1796000000)}'), findsOneWidget);
        await tapAndWait(tester, find.text('Erledigt'));
        await tapAndWait(tester, find.text('Wieder öffnen'));
      });
      expect(sent, ['PUT /api/reports/1 {"resolved":true}', 'PUT /api/reports/2 {"resolved":false}']);
    });

    testWidgets('deleting one asks first', (tester) async {
      final sent = <String>[];
      await show(tester, 'Gemeldete Probleme', {'GET /api/reports': reports}, sent, () async {
        await tapAndWait(tester, find.byTooltip('Löschen').first);
        expect(find.text('Diese Meldung löschen?'), findsOneWidget);
        await tapAndWait(tester, find.text('Abbrechen'));
        expect(sent, isEmpty);
        await tapAndWait(tester, find.byTooltip('Löschen').first);
        await tapAndWait(tester, find.widgetWithText(FilledButton, 'Löschen'));
      });
      expect(sent, ['DELETE /api/reports/1']);
    });

    testWidgets('none says so', (tester) async {
      await show(tester, 'Gemeldete Probleme', {'GET /api/reports': {'reports': []}}, [], () async {
        expect(find.text('Keine Probleme gemeldet.'), findsOneWidget);
      });
    });
  });
}
