import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/i18n.dart';
import 'package:lichtspiel/screens/dashboard.dart';

/// The owner's dashboard: the tiles, what is playing (and stopping it), the people, the play history with
/// its spans, kinds and people, and the polling that ends with the page.

http.Response _json(Object body) => http.Response.bytes(utf8.encode(jsonEncode(body)), 200, headers: {'content-type': 'application/json'});

final _now = DateTime.now().millisecondsSinceEpoch ~/ 1000;

Map<String, Object?> _dashboard({bool playing = true}) => {
      'now': _now,
      'started_at': _now - 2 * 86400 - 3 * 3600,
      'version': '0.5.5',
      'bytes_sent': 3.2e9,
      'sample_seconds': 5,
      'cores': 4,
      'max_transcodes': 2,
      'active_seconds': 300,
      'current': {'cpu': 12.4, 'cpu_server': 3, 'mem_used': 4e9, 'mem_total': 8e9, 'out_bps': 2.5e6, 'out_remote_bps': 0.5e6},
      'playing': playing
          ? [
              {
                'id': 23, 'user_id': 2, 'user': 'Lizzie', 'type': 'episode', 'title': 'Pilot', 'grandparentTitle': 'Lost', 'parentIndex': 2, 'index': 3,
                'method': 'transcode', 'client': 'Fire TV', 'local': false, 'ip': '1.2.3.4', 'out_bps': 0.5e6, 'state': 'paused', 'offset': 600000, 'duration': 2400000,
                'video': {'action': 'transcode', 'height': 1080, 'codec': 'hevc', 'hdr': true, 'out_height': 720, 'out_codec': 'h264', 'hw': true},
                'audio': {'action': 'transcode', 'language': 'de', 'codec': 'truehd', 'channels': 8, 'out_codec': 'aac', 'out_channels': 2},
              },
              {'id': 10, 'user_id': 1, 'user': 'Fabian', 'type': 'movie', 'title': 'Heat', 'year': 1995, 'method': 'direct', 'local': true, 'out_bps': 2e6, 'offset': 0, 'duration': 0},
            ]
          : [],
      'users': [
        {'id': 1, 'username': 'fabian', 'display_name': 'Fabian', 'admin': true, 'active': true, 'last_seen': _now - 180, 'client': 'Firefox', 'ip': '192.168.1.2', 'playing': 'Heat', 'out_bps': 2e6, 'last_play': _now - 60},
        {'id': 2, 'username': 'lizzie', 'active': false},
      ],
    };

Map<String, Object?> _history() {
  final today = DateTime.now();
  final noon = DateTime(today.year, today.month, today.day, 12).millisecondsSinceEpoch ~/ 1000;
  return {
    'size': 4,
    'minutes': 150.0,
    'plays': [
      [noon, 1, 'movie', 120.0],
      [noon, 2, 'episode', 20.0],
      [noon, 2, 'other', 10.0],
      [noon - 400 * 86400, 1, 'movie', 90.0], // before every span: not counted
    ],
    'titles': [{'id': 10, 'title': 'Heat', 'year': 1995, 'type': 'movie', 'plays': 3}],
    'users': [{'username': 'fabian', 'display_name': 'Fabian', 'plays': 3, 'minutes': 130.0}],
    'recent': [
      {'at': _now - 60, 'user': 'Fabian', 'minutes': 75.0, 'live': true, 'item': {'id': 10, 'type': 'movie', 'title': 'Heat'}},
      {'at': _now - 7200, 'user': 'Lizzie', 'manual': true, 'item': {'id': 23, 'type': 'episode', 'title': 'Pilot', 'grandparentTitle': 'Lost', 'parentIndex': 2, 'index': 3}},
    ],
  };
}

void main() {
  final api = Api('http://nas:8484', 't');

  /// Shows the dashboard and runs [body]; [asked] gets every request ("GET /api/dashboard/history?days=30").
  Future<void> show(WidgetTester tester, List<String> asked, Future<void> Function() body, {bool playing = true, Completer<void>? statsWait}) async {
    tester.view.physicalSize = const Size(1400, 5000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = MockClient((r) async {
      asked.add('${r.method} ${r.url.path}${r.url.query.isEmpty ? '' : '?${r.url.query}'}${r.body.isEmpty ? '' : ' ${r.body}'}');
      switch (r.url.path) {
        case '/api/dashboard':
          return _json(_dashboard(playing: playing));
        case '/api/dashboard/stats':
          await statsWait?.future;
          return _json({'samples': [for (var i = 0; i < 10; i++) {'at': _now - (10 - i) * 5, 'cpu': 10 + i, 'out_bps': 1e6 * i, 'streams': i % 3, 'transcodes': i % 2}]});
        case '/api/dashboard/history':
          return _json(_history());
      }
      return _json({});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: DashboardScreen(api: api)));
      await tester.pump();
      await tester.pump();
      await tester.pump();
      await body();
      // (Closing the page ends its polling.)
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  /// The history chart's bars.
  List<Map<String, num>> bars(WidgetTester tester) {
    final p = tester.widgetList<CustomPaint>(find.byType(CustomPaint)).map((c) => c.painter).whereType<StackedBarPainter>().single;
    return [for (final b in p.buckets) b.parts];
  }

  testWidgets('the tiles: what plays and how much is converted, bandwidth, processor, memory, who is active', (tester) async {
    await show(tester, [], () async {
      expect(find.text('Läuft seit 2 d 3 h · Version 0.5.5 · 3.2 GB gesendet · aktualisiert alle 5 s'), findsOneWidget);
      expect(find.text('1 davon umgewandelt (höchstens 2 gleichzeitig)'), findsOneWidget);
      expect(find.text('20 Mbit/s'), findsOneWidget);
      expect(find.text('16 Mbit/s lokal · 4.0 Mbit/s extern'), findsOneWidget);
      expect(find.text('12 %'), findsOneWidget);
      expect(find.text('Lichtspiel: 3 % · 4 Kerne'), findsOneWidget);
      expect(find.text('50 %'), findsOneWidget);
      expect(find.text('4.0 GB / 8.0 GB'), findsOneWidget);
      expect(find.text('von 2 · aktiv = gesehen in den letzten 5 min'), findsOneWidget);
    });
  });

  testWidgets('what is playing: the show, the episode, who, how and from where, the picture and sound', (tester) async {
    await show(tester, [], () async {
      expect(find.text('Lost'), findsOneWidget);
      expect(find.text('S2 E3 · Pilot'), findsOneWidget);
      expect(find.widgetWithText(Chip, 'Umgewandelt'), findsOneWidget);
      expect(find.widgetWithText(Chip, 'Direkt'), findsOneWidget);
      expect(find.text('Fire TV'), findsOneWidget);
      expect(find.text('Entfernt (1.2.3.4) — 4.0 Mbit/s'), findsOneWidget);
      expect(find.text('1080p (HEVC HDR) → 720p (H.264) — Umwandlung (Hardware)'), findsOneWidget);
      expect(find.text('Deutsch (TrueHD 7.1) → AAC Stereo — Umwandlung'), findsOneWidget);
      expect(find.text('⏸ Pausiert'), findsOneWidget);
      expect(find.text('10:00 / 40:00'), findsOneWidget);
    });
  });

  testWidgets('nothing playing says so', (tester) async {
    await show(tester, [], () async {
      expect(find.text('Gerade läuft nichts.'), findsOneWidget);
      expect(find.text('keine umgewandelt'), findsOneWidget);
    }, playing: false);
  });

  testWidgets('stopping asks first, and sends who, what and the message', (tester) async {
    final asked = <String>[];
    await show(tester, asked, () async {
      await tester.tap(find.byTooltip('Wiedergabe beenden').first);
      await tester.pumpAndSettle(const Duration(milliseconds: 100));
      expect(find.text('„Lost · Pilot“ endet sofort für Lizzie.'), findsOneWidget);
      await tester.tap(find.text('Abbrechen'));
      await tester.pumpAndSettle(const Duration(milliseconds: 100));
      expect(asked.where((a) => a.startsWith('POST')), isEmpty);
      await tester.tap(find.byTooltip('Wiedergabe beenden').first);
      await tester.pumpAndSettle(const Duration(milliseconds: 100));
      await tester.enterText(find.byType(TextField), 'Essen ist fertig');
      await tester.tap(find.widgetWithText(FilledButton, 'Wiedergabe beenden'));
      await tester.pump();
      await tester.pump();
      expect(asked.where((a) => a.startsWith('POST')), ['POST /api/dashboard/stop {"user":2,"item":23,"message":"Essen ist fertig"}']);
      expect(find.text('Wiedergabe beendet'), findsOneWidget);
    });
  });

  testWidgets('the people: admin, active or away, when last seen, what they watch', (tester) async {
    await show(tester, [], () async {
      expect(find.text('Fabian (Admin)'), findsOneWidget);
      expect(find.text('aktiv'), findsOneWidget);
      expect(find.text('abwesend'), findsOneWidget);
      expect(find.text('vor 3 min'), findsOneWidget);
      expect(find.text('nicht seit dem Start'), findsOneWidget);
      expect(find.text('192.168.1.2'), findsOneWidget);
    });
  });

  testWidgets('the play history: each day its bar by kind, the year by week, hours, and one person', (tester) async {
    final asked = <String>[];
    await show(tester, asked, () async {
      expect(asked, contains('GET /api/dashboard/history?days=30'));
      expect(find.text('Wiedergaben pro Tag'), findsOneWidget);
      expect(find.text('4 Wiedergaben · 2 h 30 min gesehen'), findsOneWidget);
      var b = bars(tester);
      expect(b, hasLength(30));
      expect(b.last, {'movie': 1, 'episode': 1, 'other': 1});
      expect(b.take(29).every((x) => x.isEmpty), isTrue, reason: 'a play from before the span was counted');
      // Hours instead of plays.
      await tester.tap(find.text('Stunden'));
      await tester.pump();
      expect(find.text('Geschaute Stunden pro Tag'), findsOneWidget);
      expect(bars(tester).last, {'movie': 2, 'episode': 20 / 60, 'other': 10 / 60});
      // A year goes by week.
      await tester.tap(find.text('1 J'));
      await tester.pump();
      await tester.pump();
      expect(asked, contains('GET /api/dashboard/history?days=365'));
      expect(find.text('Geschaute Stunden pro Woche'), findsOneWidget);
      expect(bars(tester).length, inInclusiveRange(52, 54));
      // One person.
      await tester.tap(find.text('Alle'));
      await tester.pumpAndSettle(const Duration(milliseconds: 100));
      await tester.tap(find.text('lizzie').last);
      await tester.pumpAndSettle(const Duration(milliseconds: 100));
      expect(asked, contains('GET /api/dashboard/history?days=365&user=2'));
      // Most watched, top people, the last plays.
      expect(find.text('3×'), findsOneWidget);
      expect(find.text('3 Wiedergaben · 2 h 10 min'), findsOneWidget);
      expect(find.text('Lost · S2E3 Pilot'), findsOneWidget);
      expect(find.text('von Hand markiert'), findsOneWidget);
      expect(find.text('1 h 15 min · läuft gerade'), findsOneWidget);
    });
  });

  testWidgets('in English the history speaks English: its title and the spans to pick', (tester) async {
    I18n.lang.value = 'en';
    addTearDown(() => I18n.lang.value = 'de');
    await show(tester, [], () async {
      expect(find.text('Plays per day'), findsOneWidget);
      for (final l in ['7 d', '30 d', '90 d', '1 y']) {
        expect(find.text(l), findsOneWidget);
      }
      expect(find.textContaining(' pro '), findsNothing);
      expect(find.text('1 J'), findsNothing);
    });
  });

  testWidgets('in German the spans are short German', (tester) async {
    await show(tester, [], () async {
      for (final l in ['7 T', '30 T', '90 T', '1 J']) {
        expect(find.text(l), findsOneWidget);
      }
    });
  });

  testWidgets('it asks again every few seconds, and no more once the page is closed', (tester) async {
    final asked = <String>[];
    await show(tester, asked, () async {
      int live() => asked.where((a) => a == 'GET /api/dashboard').length;
      expect(live(), 1);
      await tester.pump(const Duration(seconds: 5));
      await tester.pump();
      await tester.pump();
      expect(live(), 2);
    });
    final n = asked.length;
    await tester.pump(const Duration(seconds: 30));
    expect(asked.length, n);
  });

  testWidgets('closed while the curves still load: no new round starts', (tester) async {
    final asked = <String>[];
    final wait = Completer<void>();
    await show(tester, asked, () async {}, statsWait: wait);
    await http.runWithClient(() async {
      wait.complete();
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(seconds: 30));
    }, () => MockClient((r) async {
          asked.add('GET ${r.url.path}');
          return _json(_dashboard());
        }));
    expect(asked.where((a) => a == 'GET /api/dashboard'), hasLength(1));
  });
}
