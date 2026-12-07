import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/person.dart';

/// More of a person's page (screens/person.dart, beyond person_test.dart): their photos, one opened large; a photo
/// that does not load leaves the initials; a title not in the libraries opened from the grid; a link out that
/// the system cannot open is said.

http.Response _json(Object body) => http.Response.bytes(utf8.encode(jsonEncode(body)), 200, headers: {'content-type': 'application/json'});

final _details = {
  'photos': [
    {'url': 'http://img/1s.jpg', 'full': 'http://img/1.jpg'},
    {'url': 'http://img/2s.jpg', 'full': 'http://img/2.jpg'},
  ],
  'credits': [
    {'title': 'The Irishman', 'year': 2019, 'type': 'movie', 'tmdb_id': 398978, 'poster': 'http://img/p.jpg'},
  ],
};

void main() {
  final api = Api('http://nas:8484', 't');
  var opens = true;
  final launched = <String>[];

  setUp(() {
    opens = true;
    launched.clear();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/url_launcher'), (c) async {
      launched.add('${(c.arguments as Map)['url']}');
      return opens;
    });
  });
  tearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/url_launcher'), null));

  /// Pictures do not load in a test (the network answers 400): what they report is taken away.
  Future<void> frames(WidgetTester tester, [int n = 5]) async {
    for (var i = 0; i < n; i++) {
      await tester.pump(const Duration(milliseconds: 50));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      while (tester.takeException() != null) {}
    }
  }

  Future<void> show(WidgetTester tester) async {
    tester.view.physicalSize = const Size(1280, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: PersonScreen(api: api, keyId: '1', name: 'Robert De Niro')));
      await frames(tester);
    }, () => MockClient((r) async => r.url.path.endsWith('/details') ? _json(_details) : _json({'MediaContainer': {'name': 'Robert De Niro', 'photo': 'http://img/kaputt.jpg', 'Metadata': []}})));
  }

  testWidgets('the photos, one opened large; a photo that does not load leaves the initials', (tester) async {
    await show(tester);
    expect(find.text('Fotos'), findsOneWidget);
    expect(find.text('RD'), findsOneWidget, reason: 'the photo failed: the initials');
    await tester.tap(find.byType(InkWell).first);
    await frames(tester);
    expect(find.byType(InteractiveViewer), findsOneWidget);
    expect(tester.widget<Image>(find.descendant(of: find.byType(InteractiveViewer), matching: find.byType(Image))).image, isA<NetworkImage>().having((i) => i.url, 'url', 'http://img/1.jpg'));
  });

  testWidgets('a title not in the libraries, from the grid: its links; one the system cannot open is said', (tester) async {
    await show(tester);
    opens = false;
    await tester.tap(find.text('The Irishman'));
    await frames(tester, 10);
    expect(find.text('The Irishman · 2019'), findsOneWidget);
    await tester.tap(find.text('IMDb'));
    await frames(tester, 10);
    expect(launched.single, contains('imdb'));
    expect(find.text('Der Link ließ sich nicht öffnen'), findsOneWidget);
  });
}
