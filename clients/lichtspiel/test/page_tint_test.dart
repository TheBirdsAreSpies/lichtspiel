import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:image/image.dart' as img;
import 'package:lichtspiel/widgets/page_tint.dart';

/// A picture with a colour in each quarter: red top left, green top right, blue bottom left, yellow bottom right.
List<int> quarters() {
  final im = img.Image(width: 64, height: 64);
  for (var y = 0; y < 64; y++) {
    for (var x = 0; x < 64; x++) {
      final c = switch ((x < 32, y < 32)) {
        (true, true) => (255, 0, 0),
        (false, true) => (0, 255, 0),
        (true, false) => (0, 0, 255),
        (false, false) => (255, 255, 0),
      };
      im.setPixelRgb(x, y, c.$1, c.$2, c.$3);
    }
  }
  return img.encodePng(im);
}

/// A real server on the loopback (NetworkImage goes through dart:io): /good.png gives [quarters], /slow.png the
/// same after a while, anything else a 404. Every path asked lands in [asked], with its Authorization header.
class PictureServer {
  late HttpServer server;
  final asked = <String>[];
  final png = quarters();

  Future<void> start() async {
    server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((r) async {
      asked.add('${r.uri.path} ${r.headers.value('authorization') ?? '-'}');
      // No connection kept open: its idle timer would outlive the test.
      r.response.persistentConnection = false;
      if (r.uri.path == '/slow.png') await Future<void>.delayed(const Duration(milliseconds: 300));
      if (r.uri.path.endsWith('good.png') || r.uri.path == '/slow.png') {
        r.response.headers.contentType = ContentType('image', 'png');
        r.response.add(png);
      } else {
        r.response.statusCode = 404;
      }
      await r.response.close();
    });
  }

  String url(String path) => 'http://127.0.0.1:${server.port}$path';
}

void main() {
  late PictureServer pics;
  HttpOverrides? before;

  setUp(() {
    // flutter_test answers every dart:io request with a 400; the pictures here come from a real server.
    before = HttpOverrides.current;
    HttpOverrides.global = null;
  });
  tearDown(() => HttpOverrides.global = before);

  /// Lets real time pass ([ms] in all) with a frame after each step, so the pictures load and are read.
  Future<void> wait(WidgetTester tester, {int ms = 600}) async {
    for (var i = 0; i < ms ~/ 20; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 600));
  }

  /// Puts [tint] on the page (in [theme]) and lets the pictures load for real.
  Future<void> show(WidgetTester tester, Widget tint, {ThemeData? theme, int ms = 600}) async {
    await tester.pumpWidget(MaterialApp(theme: theme ?? ThemeData(brightness: Brightness.dark), home: Scaffold(body: tint)));
    await wait(tester, ms: ms);
  }

  Future<void> serve(WidgetTester tester) async {
    pics = PictureServer();
    await tester.runAsync(pics.start);
    addTearDown(() => tester.runAsync(() => pics.server.close(force: true)));
  }

  Color background(WidgetTester tester) =>
      tester.widget<ColoredBox>(find.descendant(of: find.byType(PageTint), matching: find.byType(ColoredBox))).color;

  List<Color> corners(WidgetTester tester) => [
        for (final d in tester.widgetList<DecoratedBox>(find.descendant(of: find.byType(PageTint), matching: find.byType(DecoratedBox))))
          ((d.decoration as BoxDecoration).gradient! as RadialGradient).colors.first,
      ];

  double opacity(WidgetTester tester) => tester.widget<AnimatedOpacity>(find.byType(AnimatedOpacity)).opacity;

  testWidgets('the first picture that loads gives the corners their colours, made dark', (tester) async {
    await serve(tester);
    await show(tester, PageTint(urls: [pics.url('/art-missing'), pics.url('/a/good.png')], headers: const {'Authorization': 'Bearer t'}));
    // The background picture is missing, so the poster is asked for next, both with the sign-in.
    expect(pics.asked, ['/art-missing Bearer t', '/a/good.png Bearer t']);
    expect(opacity(tester), 1);
    final c = corners(tester);
    expect(c, hasLength(4));
    // Top left red, top right green, bottom right yellow, bottom left blue: each dark, its hue kept.
    final hues = c.map((x) => HSLColor.fromColor(x).hue.round()).toList();
    expect(hues, [0, 120, 60, 240]);
    for (final x in c) {
      expect(HSLColor.fromColor(x).lightness, closeTo(.18, .01));
      expect(HSLColor.fromColor(x).saturation, lessThanOrEqualTo(.551));
    }
    // The page's ground is the mean of the four, dark as well.
    expect(HSLColor.fromColor(background(tester)).lightness, closeTo(.18, .01));
  });

  testWidgets('in the light theme the colours are made light', (tester) async {
    await serve(tester);
    await show(tester, PageTint(urls: [pics.url('/b/good.png')]), theme: ThemeData(brightness: Brightness.light));
    for (final x in corners(tester)) {
      expect(HSLColor.fromColor(x).lightness, closeTo(.88, .01));
    }
    expect(HSLColor.fromColor(background(tester)).lightness, closeTo(.88, .01));
  });

  testWidgets('no picture to be read leaves the page as it is', (tester) async {
    await serve(tester);
    await show(tester, PageTint(urls: [pics.url('/c1'), pics.url('/c2')]));
    expect(pics.asked, ['/c1 -', '/c2 -']);
    expect(opacity(tester), 0);
    expect(find.descendant(of: find.byType(PageTint), matching: find.byType(ColoredBox)), findsNothing);
  });

  testWidgets('a picture read once is not asked for again, and new addresses are read anew', (tester) async {
    await serve(tester);
    final good = pics.url('/d/good.png');
    await show(tester, PageTint(urls: [good]));
    expect(opacity(tester), 1);
    // A second page with the same picture takes the colours known already.
    await show(tester, PageTint(key: const ValueKey(2), urls: [good]));
    expect(pics.asked, ['/d/good.png -']);
    expect(opacity(tester), 1);
    // The same addresses again change nothing; others are read (here none can be, so the colours go).
    await show(tester, PageTint(key: const ValueKey(2), urls: [good]));
    expect(pics.asked, hasLength(1));
    await show(tester, PageTint(key: const ValueKey(2), urls: [pics.url('/d/gone')]));
    expect(pics.asked, ['/d/good.png -', '/d/gone -']);
    expect(opacity(tester), 0);
  });

  testWidgets('a picture that comes in after the page has gone or moved on is not used', (tester) async {
    await serve(tester);
    // The page is left while the picture is still on its way.
    await tester.pumpWidget(MaterialApp(home: Scaffold(body: PageTint(urls: [pics.url('/slow.png')]))));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await tester.pumpWidget(const MaterialApp(home: Scaffold(body: SizedBox())));
    await wait(tester);
    expect(find.byType(PageTint), findsNothing);

    // The page moves on to another title while the first one's picture is on its way: the second one's counts.
    final slow2 = '${pics.url('/slow.png')}?2';
    await tester.pumpWidget(MaterialApp(home: Scaffold(body: PageTint(urls: [slow2]))));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await show(tester, PageTint(urls: [pics.url('/e/missing')]), ms: 700);
    expect(opacity(tester), 0);
  });
}
