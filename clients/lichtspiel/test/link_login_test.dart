import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/link_login.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// Signing in with a code: the code and its QR code, asking every two seconds, signed in once when the
/// other device confirms, a fresh code when it ran out, and the error when the server cannot be reached.

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({});
    FlutterSecureStorage.setMockInitialValues({});
  });

  /// Shows the page against a server that answers the code's state from [state] (changed by the test);
  /// [asked] gets each request, [signedIn] each sign-in.
  Future<void> show(WidgetTester tester, Api api, List<String> asked, List<Api> signedIn, String Function() state, Future<void> Function() body,
      {bool unreachable = false}) async {
    var codes = 0;
    final client = MockClient((r) async {
      asked.add('${r.method} ${r.url.path}${r.body.isEmpty ? '' : ' ${r.body}'}');
      if (unreachable) throw http.ClientException('no route');
      if (r.method == 'POST' && r.url.path == '/api/link') {
        codes++;
        return _json({'id': 'id$codes', 'code': 'AB${codes}D'});
      }
      if (r.url.path.startsWith('/api/link/')) {
        final s = state();
        if (s == 'gone') return _json({'error': 'The code ran out'}, 410);
        return _json(s == 'ok' ? {'status': 'ok', 'token': 'new-token'} : {'status': 'waiting'});
      }
      return _json({});
    });
    await http.runWithClient(() async {
      await tester.pumpWidget(MaterialApp(home: LinkLoginScreen(api: api, onSignedIn: signedIn.add)));
      await tester.pump();
      await tester.pump();
      await body();
      await tester.pumpWidget(const SizedBox());
    }, () => client);
  }

  testWidgets('the code, the page to type it on with the server\'s own scheme, and the QR code', (tester) async {
    await show(tester, Api('https://kino.example.org', 't0'), [], [], () => 'waiting', () async {
      expect(find.text('AB1D'), findsOneWidget);
      expect(find.textContaining('https://kino.example.org/#/link\n'), findsOneWidget);
      expect(find.textContaining('http://https'), findsNothing);
      expect(find.byType(QrImageView), findsOneWidget);
    });
  });

  testWidgets('it asks every two seconds and signs in once the other device confirmed, with the new token', (tester) async {
    final api = Api('http://nas:8484');
    final asked = <String>[], signedIn = <Api>[];
    var state = 'waiting';
    await show(tester, api, asked, signedIn, () => state, () async {
      expect(asked, ['POST /api/link {"device":"Lichtspiel App"}']);
      await tester.pump(const Duration(seconds: 2));
      await tester.pump();
      await tester.pump(const Duration(seconds: 2));
      await tester.pump();
      expect(asked.where((a) => a == 'GET /api/link/id1'), hasLength(2));
      expect(signedIn, isEmpty);
      state = 'ok';
      await tester.pump(const Duration(seconds: 2));
      for (var i = 0; i < 5; i++) {
        await tester.pump();
      }
      expect(signedIn, [api]);
      expect(api.token, 'new-token');
      final n = asked.length;
      await tester.pump(const Duration(seconds: 10));
      expect(asked.length, n, reason: 'it kept asking after the sign-in');
    });
    expect((await SharedPreferences.getInstance()).getString('server'), 'http://nas:8484');
  });

  testWidgets('a code that ran out is replaced by a fresh one', (tester) async {
    final asked = <String>[];
    var state = 'gone';
    await show(tester, Api('http://nas:8484'), asked, [], () => state, () async {
      expect(find.text('AB1D'), findsOneWidget);
      await tester.pump(const Duration(seconds: 2));
      state = 'waiting';
      for (var i = 0; i < 5; i++) {
        await tester.pump();
      }
      expect(find.text('AB2D'), findsOneWidget);
      await tester.pump(const Duration(seconds: 2));
      await tester.pump();
      expect(asked.last, 'GET /api/link/id2');
      // The old code's timer is gone: one question every two seconds, not two.
      final before = asked.length;
      await tester.pump(const Duration(seconds: 2));
      await tester.pump();
      expect(asked.length - before, 1);
    });
  });

  testWidgets('a server out of reach says so, and "Try again" asks for a code anew', (tester) async {
    final asked = <String>[];
    await show(tester, Api('http://nas:8484'), asked, [], () => 'waiting', () async {
      expect(find.byType(QrImageView), findsNothing);
      expect(find.text('Erneut versuchen'), findsOneWidget);
      await tester.tap(find.text('Erneut versuchen'));
      await tester.pump();
      await tester.pump();
      expect(asked.where((a) => a.startsWith('POST /api/link')), hasLength(2));
    }, unreachable: true);
  });

  testWidgets('leaving the page stops the asking', (tester) async {
    final asked = <String>[];
    await show(tester, Api('http://nas:8484'), asked, [], () => 'waiting', () async {});
    final n = asked.length;
    await tester.pump(const Duration(seconds: 10));
    expect(asked.length, n);
  });
}
