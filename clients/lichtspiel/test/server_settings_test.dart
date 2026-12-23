import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/i18n.dart';
import 'package:lichtspiel/screens/server_settings.dart';

/// Admin → Server settings: what is shown, only what changed is sent (numbers as numbers), what the
/// server says back, a choice the list does not know kept, ffmpeg and the graphics chip, English in English.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

Map<String, Object?> _settings() => {
      'settings': {
        'server_name': 'Kino', 'port': 8484, 'max_remote_plays': 0, 'paused_stop_minutes': 7, 'sort_ignore_articles': true,
        'relay_secret': 'geheim123', 'scan_interval_minutes': 60, 'http_redirect_port': 0, 'music_details': true,
        'loudness_behaviour': 'never', 'credits_markers_behaviour': 'asap', 'intro_markers_behaviour': 'asap',
      },
      'port_in_use': 8484,
      'data_dir': '/data',
      'lan_url': 'http://192.168.1.5:8484',
      'credits_marker_choices': [{'value': 'never', 'label': 'never'}, {'value': 'scheduled', 'label': 'as a scheduled task'}, {'value': 'asap', 'label': 'as a scheduled task and when media is added'}],
      'scan_intervals': [{'minutes': 60, 'label': 'stündlich'}, {'minutes': 1440, 'label': 'täglich'}],
    };

void main() {
  final api = Api('http://nas:8484', 't');

  /// Shows the page; [sent] gets each PUT's body, [answer] is the answer to it.
  Future<void> show(WidgetTester tester, List<Map<String, dynamic>> sent, Future<void> Function() body,
      {Map<String, Object?> transcoder = const {}, Map<String, Object?> answer = const {}, bool fail = false, List<String>? asked}) async {
    tester.view.physicalSize = const Size(1200, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      asked?.add('${r.method} ${r.url.path}');
      if (r.method == 'PUT') {
        sent.add(jsonDecode(r.body) as Map<String, dynamic>);
        return _json(answer);
      }
      if (r.url.path == '/api/settings') return fail ? _json({'error': 'Nur für Admins'}, 403) : _json(_settings());
      if (r.url.path == '/api/transcoder') return _json(transcoder);
      return _json({});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: ServerSettingsScreen(api: api)));
      await tester.pump();
      await tester.pump();
      await tester.pump();
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  Future<void> tab(WidgetTester tester, String name) async {
    // (The tab bar scrolls: the last tabs lie beyond its edge.)
    await tester.ensureVisible(find.widgetWithText(Tab, name));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(Tab, name));
    await tester.pumpAndSettle();
  }

  Future<void> save(WidgetTester tester) async {
    await tester.tap(find.text('Speichern'));
    await tester.pump();
    await tester.pump();
    await tester.pump();
  }

  testWidgets('the folders for pictures and .nfo files are folded away under "Erweitert"', (tester) async {
    await show(tester, [], () async {
      await tab(tester, 'Film- und Seriendetails');
      expect(find.text('Ordner für .nfo-Dateien'), findsNothing);
      await tester.ensureVisible(find.text('Erweitert'));
      await tester.tap(find.text('Erweitert'));
      await tester.pumpAndSettle();
      expect(find.text('Ordner für .nfo-Dateien'), findsOneWidget);
      expect(find.text('Ordner für Bilder'), findsOneWidget);
    });
  });

  testWidgets('the first tab: the data folder and the server\'s name and port', (tester) async {
    await show(tester, [], () async {
      expect(find.text('Datenordner auf dem Server: /data'), findsOneWidget);
      expect(tester.widget<TextField>(find.widgetWithText(TextField, 'Servername')).controller!.text, 'Kino');
      expect(tester.widget<TextField>(find.widgetWithText(TextField, 'Port')).controller!.text, '8484');
    });
  });

  testWidgets('nothing changed sends only the time zone; a change sends just it, a number as a number', (tester) async {
    final sent = <Map<String, dynamic>>[];
    final asked = <String>[];
    await show(tester, sent, () async {
      await save(tester);
      expect(sent.single.keys, ['utc_offset_minutes']);
      expect(sent.single['utc_offset_minutes'], -DateTime.now().timeZoneOffset.inMinutes);
      await tester.enterText(find.widgetWithText(TextField, 'Servername'), 'Lichtspiel');
      await tester.enterText(find.widgetWithText(TextField, 'Port'), ' 9000 ');
      await save(tester);
      expect(sent.last, {'utc_offset_minutes': -DateTime.now().timeZoneOffset.inMinutes, 'server_name': 'Lichtspiel', 'port': 9000});
      // It loads again after saving.
      expect(asked.where((a) => a == 'GET /api/settings'), hasLength(3));
    }, asked: asked);
  });

  testWidgets('what the server says back: saved, titles being reloaded, a restart needed', (tester) async {
    await show(tester, [], () async {
      await save(tester);
      expect(find.text('Gespeichert · Details für 12 Titel werden neu geladen · Neustart nötig für: port'), findsOneWidget);
    }, answer: {'refetching': 12, 'restart_needed': 'Neustart nötig für: port'});
  });

  testWidgets('when the loudness is measured is a choice; with an older server on or off', (tester) async {
    final sent = <Map<String, dynamic>>[];
    await show(tester, sent, () async {
      await tab(tester, 'Geplante Aufgaben');
      expect(find.widgetWithText(CheckboxListTile, 'Vorschaubilder erzeugen'), findsOneWidget);
      await tester.tap(find.text('nie'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('als geplante Aufgabe').last);
      await tester.pumpAndSettle();
      await save(tester);
      expect(sent.last['loudness_behaviour'], 'scheduled');
    });
  });

  testWidgets('a tick, a choice, and a choice the list does not know is kept and shown', (tester) async {
    final sent = <Map<String, dynamic>>[];
    await show(tester, sent, () async {
      await tab(tester, 'Netzwerk');
      expect(find.text('Adresse im Heimnetz: http://192.168.1.5:8484'), findsOneWidget);
      expect(find.text('Unbegrenzt'), findsWidgets);
      // 7 minutes is not among the choices: it stays, as "7".
      expect(find.text('7'), findsOneWidget);
      await tester.tap(find.text('Unbegrenzt').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('3').last);
      await tester.pumpAndSettle();
      await tab(tester, 'Bibliothek');
      await tester.tap(find.text('Artikel beim Sortieren ignorieren'));
      await tester.pump();
      await tester.tap(find.text('stündlich'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('täglich').last);
      await tester.pumpAndSettle();
      await save(tester);
    });
    expect(sent.single..remove('utc_offset_minutes'), {'max_remote_plays': 3, 'sort_ignore_articles': false, 'scan_interval_minutes': 1440});
  });

  testWidgets('music details online: a tick under the details, sent when switched off', (tester) async {
    final sent = <Map<String, dynamic>>[];
    await show(tester, sent, () async {
      await tab(tester, 'Film- und Seriendetails');
      final row = find.widgetWithText(CheckboxListTile, 'Musik-Details online');
      await tester.ensureVisible(row);
      await tester.pumpAndSettle();
      expect(tester.widget<CheckboxListTile>(row).value, isTrue);
      expect(find.text('Bilder und Biografien der Künstler, Album-Cover und Erscheinungsdaten von MusicBrainz.'), findsOneWidget);
      await tester.tap(row);
      await tester.pump();
      await save(tester);
    });
    expect(sent.single..remove('utc_offset_minutes'), {'music_details': false});
  });

  testWidgets('the secret is hidden', (tester) async {
    await show(tester, [], () async {
      await tab(tester, 'Netzwerk');
      expect(tester.widget<TextField>(find.widgetWithText(TextField, 'Relay (Geheimnis)')).obscureText, isTrue);
    });
  });

  testWidgets('the transcoder tab says whether ffmpeg is there and which graphics chip works', (tester) async {
    await show(tester, [], () async {
      await tab(tester, 'Transcoder');
      expect(find.text('ffmpeg gefunden: 7.1'), findsOneWidget);
      expect(find.text('Hardware-Encoder: vaapi, qsv'), findsOneWidget);
      expect(find.text('Funktioniert hier: vaapi'), findsOneWidget);
      expect(find.text('Konvertiert mit: vaapi'), findsOneWidget);
    }, transcoder: {'ffmpeg_found': true, 'ffmpeg_version': '7.1', 'hardware_encoders': ['vaapi', 'qsv'], 'hardware_working': ['vaapi'], 'hw_in_use': 'vaapi'});
    await show(tester, [], () async {
      await tab(tester, 'Transcoder');
      expect(find.textContaining('ffmpeg wurde nicht gefunden'), findsOneWidget);
      expect(find.text('Keiner davon funktioniert hier, der Prozessor konvertiert.'), findsOneWidget);
      expect(find.text('Konvertiert mit: dem Prozessor (Software)'), findsOneWidget);
    }, transcoder: {'ffmpeg_found': false, 'hardware_encoders': ['nvenc'], 'hardware_working': [], 'hw_in_use': 'none'});
  });

  testWidgets('a server that refuses shows why', (tester) async {
    await show(tester, [], () async {
      expect(find.textContaining('Nur für Admins'), findsOneWidget);
    }, fail: true);
  });

  testWidgets('in English every field is English, also the http:// redirect', (tester) async {
    I18n.lang.value = 'en';
    addTearDown(() => I18n.lang.value = 'de');
    await show(tester, [], () async {
      await tab(tester, 'Networking');
      expect(find.text('Pass http:// on to https:// from port'), findsOneWidget);
      expect(find.textContaining('umleiten'), findsNothing);
    });
  });
}
