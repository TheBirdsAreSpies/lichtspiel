import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lichtspiel/api.dart';
import 'package:lichtspiel/theme_music.dart';
import 'package:media_kit/media_kit.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/mpv.dart';

/// A title's theme music (lib/theme_music.dart) over the stand-in for mpv: a title page plays its theme, a
/// season's page goes on with it, the player and other pages fade it out, back from another page it plays
/// again but not back from the player; menus and dialogs leave it alone; off or once only as set; a theme that
/// fails or ends is let go; the app going to the background fades it out.

final _api = Api('http://nas:8484', 't');

/// A title page as DetailScreen is one: it says it is one while it is built and its theme once "loaded".
class _Title extends StatefulWidget {
  final String id;
  const _Title(this.id);
  @override
  State<_Title> createState() => _TitleState();
}

class _TitleState extends State<_Title> {
  Route<dynamic>? route;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (route == null) {
      route = ModalRoute.of(context);
      ThemeMusic.instance.pending(route);
      Future(() => ThemeMusic.instance.page(route, _api, widget.id));
    }
  }

  @override
  void dispose() {
    ThemeMusic.instance.gone(route);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(body: Text('Titel ${widget.id}'));
}

/// The player as PlayerScreen is one: it says so as it is built.
class _Player extends StatefulWidget {
  const _Player();
  @override
  State<_Player> createState() => _PlayerState();
}

class _PlayerState extends State<_Player> {
  bool told = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!told) {
      told = true;
      ThemeMusic.instance.player(ModalRoute.of(context));
    }
  }

  @override
  Widget build(BuildContext context) => const Scaffold(body: Text('Player'));
}

void main() {
  final mpvs = <FakeMpv>[];
  // (Each test its own themes: the music remembers the last one it played.)
  var n = 0;
  String id() => '${++n}';
  final nav = GlobalKey<NavigatorState>();

  setUp(() {
    mpvs.clear();
    SharedPreferences.setMockInitialValues({});
    ThemeMusic.makePlayer = () {
      final m = FakeMpv();
      mpvs.add(m);
      return Player(platformPlayer: m);
    };
  });
  tearDown(() => ThemeMusic.makePlayer = Player.new);

  Future<void> app(WidgetTester tester, Widget home) async {
    await tester.pumpWidget(MaterialApp(navigatorKey: nav, navigatorObservers: [ThemeMusic.instance], home: home));
    await tester.pump();
    await tester.pump();
  }

  Future<void> push(WidgetTester tester, Widget page) async {
    unawaited(nav.currentState!.push(MaterialPageRoute(builder: (_) => page)));
    await tester.pumpAndSettle();
  }

  Future<void> back(WidgetTester tester) async {
    nav.currentState!.pop();
    await tester.pumpAndSettle();
  }

  /// The fade (2 s) is over.
  Future<void> faded(WidgetTester tester) => tester.pump(const Duration(seconds: 3));

  List<String> opened() => [for (final m in mpvs) if (m.opened != null) m.opened!.uri];
  bool playing(FakeMpv m) => !m.calls.contains('dispose');

  /// Ends with a page of another kind, so nothing plays on in the next test.
  Future<void> leave(WidgetTester tester) async {
    await push(tester, const Scaffold(body: Text('Andere Seite')));
    await faded(tester);
    await tester.pumpWidget(const SizedBox());
  }

  testWidgets('a title page plays its theme quietly and over and over, with the sign-in', (tester) async {
    final a = id();
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(a));
    expect(opened(), ['http://nas:8484/library/metadata/$a/theme']);
    expect(mpvs.single.opened!.httpHeaders, _api.auth);
    expect(mpvs.single.calls.take(2), ['volume 50.0', 'playlist single']);
    await leave(tester);
  });

  testWidgets('muted and unmuted while it plays; muted stays for the next title', (tester) async {
    final a = id(), b = id();
    final music = ThemeMusic.instance;
    await app(tester, const Scaffold(body: Text('Start')));
    expect(music.sound.value.playing, isFalse);
    await push(tester, _Title(a));
    expect(music.sound.value, (playing: true, muted: false));
    await music.mute(true);
    await tester.pump();
    expect(music.sound.value, (playing: true, muted: true));
    expect(mpvs.single.calls.last, 'volume 0.0');
    await push(tester, _Title(b));
    await faded(tester);
    expect(mpvs[1].calls.first, 'volume 0.0');
    await music.mute(false);
    expect(mpvs[1].calls.last, 'volume 50.0');
    await leave(tester);
    expect(music.sound.value.playing, isFalse);
  });

  testWidgets('another title fades the first out; back from it the first plays again', (tester) async {
    final a = id(), b = id();
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(a));
    await push(tester, _Title(b));
    await faded(tester);
    expect(opened(), ['http://nas:8484/library/metadata/$a/theme', 'http://nas:8484/library/metadata/$b/theme']);
    expect(playing(mpvs[0]), isFalse, reason: 'faded out and let go');
    expect(mpvs[0].calls.where((c) => c.startsWith('volume')).length, greaterThan(5), reason: 'step by step');
    expect(playing(mpvs[1]), isTrue);
    await back(tester);
    await faded(tester);
    expect(mpvs, hasLength(3));
    expect(mpvs[2].opened!.uri, endsWith('/$a/theme'));
    expect(playing(mpvs[1]), isFalse);
    await leave(tester);
  });

  testWidgets('a season\'s page with its show\'s theme: it goes on, not again from the start', (tester) async {
    final a = id();
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(a));
    await push(tester, _Title(a));
    await faded(tester);
    expect(mpvs, hasLength(1));
    expect(playing(mpvs.single), isTrue);
    await back(tester);
    expect(mpvs, hasLength(1));
    await leave(tester);
  });

  testWidgets('the player fades it out; back from the player it does not start again', (tester) async {
    final a = id();
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(a));
    await push(tester, const _Player());
    await faded(tester);
    expect(playing(mpvs.single), isFalse);
    await back(tester);
    await faded(tester);
    expect(mpvs, hasLength(1), reason: 'the page has had its music');
    await leave(tester);
  });

  testWidgets('another kind of page stops it; back on the title it plays again; back to the start it stops', (tester) async {
    final a = id();
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(a));
    await push(tester, const Scaffold(body: Text('Einstellungen')));
    await faded(tester);
    expect(playing(mpvs.single), isFalse);
    await back(tester);
    expect(mpvs, hasLength(2));
    await back(tester);
    await faded(tester);
    expect(playing(mpvs[1]), isFalse);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a dialog or a menu over the page: the music goes on', (tester) async {
    final a = id();
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(a));
    unawaited(showDialog(context: nav.currentContext!, builder: (_) => const AlertDialog(content: Text('Frage'))));
    await tester.pumpAndSettle();
    await faded(tester);
    expect(playing(mpvs.single), isTrue);
    await back(tester);
    expect(playing(mpvs.single), isTrue);
    expect(mpvs, hasLength(1));
    await leave(tester);
  });

  testWidgets('a page replaced by a title page plays its theme; the old page is forgotten', (tester) async {
    final a = id();
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, const Scaffold(body: Text('Suche')));
    unawaited(nav.currentState!.pushReplacement(MaterialPageRoute(builder: (_) => _Title(a))));
    await tester.pumpAndSettle();
    expect(opened(), ['http://nas:8484/library/metadata/$a/theme']);
    nav.currentState!.removeRoute(ModalRoute.of(tester.element(find.text('Titel $a')))!);
    await tester.pumpAndSettle();
    await tester.pumpWidget(const SizedBox());
    await faded(tester);
  });

  testWidgets('a title without a theme, or the theme switched off: nothing plays', (tester) async {
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, const _Title(''));
    expect(mpvs, isEmpty);
    await leave(tester);

    SharedPreferences.setMockInitialValues({ThemeMusic.playKey: false});
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(id()));
    expect(mpvs, isEmpty);
    await leave(tester);
  });

  testWidgets('only once: it is not looped, and when it ends it is let go', (tester) async {
    SharedPreferences.setMockInitialValues({ThemeMusic.loopKey: false});
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(id()));
    expect(mpvs.single.calls, contains('playlist none'));
    mpvs.single.end();
    await tester.pump();
    expect(playing(mpvs.single), isFalse);
    await leave(tester);
  });

  testWidgets('a theme that cannot be played is let go quietly', (tester) async {
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(id()));
    mpvs.single.fail('404');
    await tester.pump();
    expect(playing(mpvs.single), isFalse);
    await leave(tester);
  });

  testWidgets('the app going to the background fades it out', (tester) async {
    ThemeMusic.instance.watchApp();
    ThemeMusic.instance.watchApp();
    await app(tester, const Scaffold(body: Text('Start')));
    await push(tester, _Title(id()));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    await faded(tester);
    expect(playing(mpvs.single), isTrue);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await faded(tester);
    expect(playing(mpvs.single), isFalse);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await leave(tester);
  });

  test('without a page nothing happens', () {
    ThemeMusic.instance.pending(null);
    ThemeMusic.instance.page(null, _api, '1');
    ThemeMusic.instance.player(null);
    expect(mpvs, isEmpty);
  });
}
