import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/screens/home.dart';
import 'package:lichtspiel/screens/library.dart';
import 'package:lichtspiel/screens/plugins.dart';
import 'package:lichtspiel/screens/search.dart';
import 'package:lichtspiel/screens/shell.dart';
import 'package:lichtspiel/widgets/tv_field.dart' show onTv;
import 'package:shared_preferences/shared_preferences.dart';

import 'support/server.dart';

/// More of the frame (screens/shell.dart): a TV's menu at the side (only icons, with the remote in it the
/// names; ☰ into it and back into the page, the remote starting on the start page and going into a page chosen),
/// Ctrl+F for the search, a tab that is not there after turning the screen, a plugin's page from the list of
/// libraries, and sorting the menu by dragging.

final _api = Api('http://nas:8484', 't');

FakeServer _server() => FakeServer({
      '/api/me': (_) => {'admin': false},
      '/library/sections': (_) => {
            'MediaContainer': {
              'Directory': [
                {'key': '1', 'type': 'movie', 'title': 'Filme', 'count': 120},
                {'key': '4', 'type': 'photo', 'title': 'Fotos', 'count': 12},
              ],
            },
          },
      '/api/upcoming': (_) => {
            'entries': [
              {'kind': 'movie', 'title': 'Dune', 'date': '2030-01-01'},
            ],
          },
      '/api/plugins/panels': (_) => {
            'panels': [
              {'id': 'wrapped', 'name': 'Jahresrückblick', 'sidebar': true},
            ],
          },
    });

Future<void> _shell(WidgetTester tester, FakeServer server, Size size) async {
  bigWindow(tester, size: size);
  await server.run(() async {
    // As in the app: the shell comes after the sign-in, not in the very first frame.
    await tester.pumpWidget(const MaterialApp(home: SizedBox()));
    await tester.pumpWidget(MaterialApp(home: AppShell(api: _api, onSignOut: () {})));
    await settle(tester);
  });
  addTearDown(() => server.run(() => tester.pumpWidget(const SizedBox())));
}

Future<void> _key(WidgetTester tester, FakeServer server, LogicalKeyboardKey k) => server.run(() async {
      await tester.sendKeyEvent(k);
      await settle(tester);
    });

/// The widget of type [T] the remote is in, if any.
bool _focusIn<T extends Widget>() => FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<T>() != null;

void main() {
  setUp(() => SharedPreferences.setMockInitialValues({}));

  group('a TV', () {
    setUp(() => onTv = true);
    tearDown(() => onTv = false);

    testWidgets('the menu as icons; ☰ takes the remote into it, where it shows the names, and back into the page', (tester) async {
      final server = _server();
      await _shell(tester, server, const Size(1280, 720));
      expect(find.byType(NavigationRail), findsNothing);
      expect(find.text('Filme'), findsNothing, reason: 'only the icons');
      expect(find.byIcon(Icons.movie_outlined), findsOneWidget);
      await server.run(() => tester.pump(const Duration(seconds: 11)));
      expect(_focusIn<HomeScreen>(), isTrue, reason: 'the remote starts on the start page');

      await _key(tester, server, LogicalKeyboardKey.contextMenu);
      expect(find.text('Filme'), findsOneWidget, reason: 'open with the names');
      expect(find.text('Startseite'), findsOneWidget);
      expect(_focusIn<HomeScreen>(), isFalse);

      await _key(tester, server, LogicalKeyboardKey.contextMenu);
      await server.run(() => tester.pump(const Duration(seconds: 11)));
      expect(_focusIn<HomeScreen>(), isTrue);
      expect(find.text('Filme'), findsNothing, reason: 'closed again');
    });

    testWidgets('an entry chosen opens its page and takes the remote into it; the search is first', (tester) async {
      final server = _server();
      await _shell(tester, server, const Size(1280, 720));
      await _key(tester, server, LogicalKeyboardKey.contextMenu);
      await server.run(() async {
        await tester.tap(find.text('Filme'));
        await settle(tester);
        await tester.pump(const Duration(seconds: 5));
      });
      expect(tester.widget<LibraryScreen>(find.byType(LibraryScreen)).section['title'], 'Filme');
      await _key(tester, server, LogicalKeyboardKey.contextMenu);
      await server.run(() async {
        await tester.tap(find.text('Suchen'));
        await settle(tester);
      });
      expect(find.byType(SearchScreen), findsOneWidget);
    });
  });

  testWidgets('Ctrl+F opens the search', (tester) async {
    final server = _server();
    await _shell(tester, server, const Size(1280, 900));
    await server.run(() async {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await settle(tester);
    });
    expect(find.byType(SearchScreen), findsOneWidget);
  });

  testWidgets('a library open, then the screen turned to a phone\'s: back on the start page', (tester) async {
    final server = _server();
    await _shell(tester, server, const Size(1280, 900));
    await server.run(() async {
      await tester.tap(find.descendant(of: find.byType(NavigationRail), matching: find.text('Fotos')));
      await settle(tester);
    });
    expect(find.byType(LibraryScreen), findsOneWidget);
    tester.view.physicalSize = const Size(400, 860);
    await server.run(() => settle(tester));
    expect(tester.widget<NavigationBar>(find.byType(NavigationBar)).selectedIndex, 0);
  });

  testWidgets('a phone: the list of libraries counts what is in a photo library and opens a plugin\'s page', (tester) async {
    final server = _server();
    await _shell(tester, server, const Size(400, 860));
    await server.run(() async {
      await tester.tap(find.text('Bibliotheken'));
      await settle(tester);
    });
    expect(find.text('12 Einträge'), findsOneWidget);
    await server.run(() async {
      await tester.tap(find.text('Jahresrückblick'));
      await settle(tester);
    });
    final page = tester.widget<PluginPageScreen>(find.byType(PluginPageScreen));
    expect(page.id, 'wrapped');
    expect(page.on, {'wrapped'});
  });

  testWidgets('the menu sorted by dragging', (tester) async {
    final changes = <String>[];
    await tester.pumpWidget(MaterialApp(
      home: MenuEditScreen(
        entries: const [
          (key: 's1', icon: Icons.movie_outlined, label: 'Filme', pinned: true),
          (key: 's2', icon: Icons.tv, label: 'Serien', pinned: true),
          (key: 'stats', icon: Icons.insights, label: 'Statistik', pinned: true),
        ],
        onChanged: (order, hidden) => changes.add('${order.join(',')} / ${hidden.join(',')}'),
      ),
    ));
    final handle = find.descendant(of: find.widgetWithText(ListTile, 'Filme'), matching: find.byIcon(Icons.drag_indicator));
    final g = await tester.startGesture(tester.getCenter(handle));
    for (var i = 0; i < 5; i++) {
      await g.moveBy(const Offset(0, 12));
      await tester.pump(const Duration(milliseconds: 16));
    }
    await g.up();
    await tester.pumpAndSettle();
    expect(changes.single, 's2,s1,stats / ');
  });
}
