import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

/// A stand-in for the server the screens' tests talk to. [routes] answers by "METHOD /path" or by "/path"
/// alone (a handler gets the request; it returns JSON, or an [http.Response] for anything else); what is
/// not there gets `{}`. Every request that changes something lands in [sent] as
/// "METHOD /path?query {body}", every request at all in [asked] as "METHOD /path?query".
class FakeServer {
  FakeServer(this.routes);
  final Map<String, Object? Function(http.Request r)> routes;
  final sent = <String>[];
  final asked = <String>[];

  static http.Response json(Object? body, [int status = 200]) =>
      http.Response.bytes(utf8.encode(jsonEncode(body)), status, headers: {'content-type': 'application/json'});

  MockClient get client => MockClient((r) async {
        final at = '${r.url.path}${r.url.hasQuery ? '?${r.url.query}' : ''}';
        asked.add('${r.method} $at');
        if (r.method != 'GET') sent.add('${r.method} $at${r.body.isEmpty ? '' : ' ${r.body}'}');
        final h = routes['${r.method} ${r.url.path}'] ?? routes[r.url.path];
        final out = h == null ? const <String, Object?>{} : h(r);
        return out is http.Response ? out : json(out);
      });

  /// Runs [body] with this server answering every request made inside it (also the ones a tap starts).
  Future<T> run<T>(Future<T> Function() body) => http.runWithClient(body, () => client);
}

/// A large window, so a whole page is laid out (and found) at once.
void bigWindow(WidgetTester tester, {Size size = const Size(1280, 2000)}) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
}

/// Lets the answers come in and the page settle (without waiting for endless animations).
Future<void> settle(WidgetTester tester, [int frames = 10]) async {
  for (var i = 0; i < frames; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
}

/// A button on the page that starts [action] with the page's context.
Widget launcher(Future<void> Function(BuildContext c) action) =>
    MaterialApp(home: Scaffold(body: Builder(builder: (c) => TextButton(onPressed: () => action(c), child: const Text('los')))));
