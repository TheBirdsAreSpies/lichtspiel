import 'dart:async';
import 'dart:ui' as ui;
import 'package:material_ui/material_ui.dart';

/// A title's page with its picture switched off takes on the picture's colours, as in Plex (and the web apps):
/// one in each corner, made dark (light in the light theme) so the page reads over them. The first of [urls] that
/// can be read gives them (the background picture, else the poster).
class PageTint extends StatefulWidget {
  final List<String> urls;
  final Map<String, String>? headers;
  const PageTint({super.key, required this.urls, this.headers});

  @override
  State<PageTint> createState() => _PageTintState();
}

/// The four corners' colours of a picture (top left, top right, bottom left, bottom right) and their mean, by address.
final _known = <String, List<Color>?>{};

class _PageTintState extends State<PageTint> {
  List<Color>? colors;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(PageTint old) {
    super.didUpdateWidget(old);
    if (old.urls.join(' ') != widget.urls.join(' ')) _load();
  }

  Future<void> _load() async {
    final want = widget.urls.join(' ');
    for (final u in widget.urls) {
      final c = _known.containsKey(u) ? _known[u] : (_known[u] = await _corners(u));
      if (!mounted || widget.urls.join(' ') != want) return;
      if (c != null) {
        setState(() => colors = c);
        return;
      }
    }
    if (mounted) setState(() => colors = null);
  }

  /// The picture made small, then each quarter's average.
  Future<List<Color>?> _corners(String url) async {
    const n = 32;
    final done = Completer<ui.Image?>();
    final stream = ResizeImage(NetworkImage(url, headers: widget.headers), width: n, height: n).resolve(ImageConfiguration.empty);
    late final ImageStreamListener l;
    l = ImageStreamListener((info, _) {
      if (!done.isCompleted) done.complete(info.image.clone());
      stream.removeListener(l);
    }, onError: (_, _) {
      if (!done.isCompleted) done.complete(null);
      stream.removeListener(l);
    });
    stream.addListener(l);
    final img = await done.future;
    if (img == null) return null;
    final data = await img.toByteData(format: ui.ImageByteFormat.rawRgba);
    final w = img.width, h = img.height;
    img.dispose();
    if (data == null || w < 2 || h < 2) return null;
    final sums = List.generate(4, (_) => [0.0, 0.0, 0.0, 0.0]);
    for (var y = 0; y < h; y++) {
      for (var x = 0; x < w; x++) {
        final o = (y * w + x) * 4, s = sums[(y < h / 2 ? 0 : 2) + (x < w / 2 ? 0 : 1)];
        s[0] += data.getUint8(o);
        s[1] += data.getUint8(o + 1);
        s[2] += data.getUint8(o + 2);
        s[3]++;
      }
    }
    final avg = [for (final s in sums) Color.fromARGB(255, s[0] ~/ s[3], s[1] ~/ s[3], s[2] ~/ s[3])];
    int mean(int Function(Color) f) => avg.map(f).reduce((a, b) => a + b) ~/ 4;
    return [...avg, Color.fromARGB(255, mean((c) => (c.r * 255).round()), mean((c) => (c.g * 255).round()), mean((c) => (c.b * 255).round()))];
  }

  /// A colour as one for a page's background: its hue kept, not too bright a colour, dark or light.
  static Color _shade(Color c, bool light) {
    final h = HSLColor.fromColor(c);
    return h.withSaturation(h.saturation.clamp(0, .55)).withLightness(light ? .88 : .18).toColor();
  }

  @override
  Widget build(BuildContext context) {
    final c = colors;
    final light = Theme.of(context).brightness == Brightness.light;
    Widget corner(Alignment at, Color col) => DecoratedBox(
          decoration: BoxDecoration(gradient: RadialGradient(center: at, radius: 1.4, colors: [_shade(col, light), _shade(col, light).withValues(alpha: 0)], stops: const [0, .7])),
        );
    return IgnorePointer(
      child: AnimatedOpacity(
        opacity: c == null ? 0 : 1,
        duration: const Duration(milliseconds: 500),
        child: c == null
            ? const SizedBox.expand()
            : Stack(fit: StackFit.expand, children: [
                ColoredBox(color: _shade(c[4], light)),
                corner(Alignment.topLeft, c[0]),
                corner(Alignment.topRight, c[1]),
                corner(Alignment.bottomRight, c[3]),
                corner(Alignment.bottomLeft, c[2]),
              ]),
      ),
    );
  }
}
