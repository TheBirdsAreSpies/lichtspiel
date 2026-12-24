import 'dart:async';
import 'dart:io';
import 'dart:ui' show Codec, ImmutableBuffer;
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

/// The server's pictures kept on this device, so posters are there at once when the app starts again. Only
/// addresses with the title's change time (?v=): a changed picture has another one. Emptied at signing out.
class PictureStore {
  static Future<Directory> Function() cacheDir = getApplicationCacheDirectory;
  static Directory? _dir; // null until [open]: pictures then come straight from the server
  static int maxBytes = 300 * 1024 * 1024;
  static const fresh = Duration(days: 7); // then asked for again (the kept one shows when that fails)
  static int _written = 0;
  static final _client = HttpClient()..connectionTimeout = const Duration(seconds: 10);

  static Future<void> open() async {
    try {
      _dir = await Directory('${(await cacheDir()).path}${Platform.pathSeparator}pictures').create(recursive: true);
      unawaited(_trim());
    } catch (e) {
      debugPrint('Pictures are not kept on this device: $e');
    }
  }

  @visibleForTesting
  static void close() => _dir = null;

  static File? _file(String url) {
    final dir = _dir;
    if (dir == null || !url.contains('/library/metadata/') || !(Uri.tryParse(url)?.queryParameters.containsKey('v') ?? false)) return null;
    // (The whole address, so it is never another picture's; "*" may not be in a file name on Windows.)
    final name = Uri.encodeComponent(url).replaceAll('*', '%2A');
    return name.length > 200 ? null : File('${dir.path}${Platform.pathSeparator}$name');
  }

  static bool keeps(String url) => _file(url) != null;

  static Future<Uint8List> bytes(String url, Map<String, String>? headers) async {
    final f = _file(url);
    Uint8List? old;
    if (f != null) {
      try {
        final s = await f.stat();
        if (s.type == FileSystemEntityType.file && s.size > 0) {
          old = await f.readAsBytes();
          if (DateTime.now().difference(s.modified) < fresh) return old;
        }
      } catch (_) {} // (asked for from the server)
    }
    try {
      final req = await _client.getUrl(Uri.parse(url));
      headers?.forEach(req.headers.set);
      final r = await req.close();
      if (r.statusCode != 200) {
        await r.drain<void>();
        throw NetworkImageLoadException(statusCode: r.statusCode, uri: Uri.parse(url));
      }
      final b = await consolidateHttpClientResponseBytes(r);
      if (b.isEmpty) throw NetworkImageLoadException(statusCode: r.statusCode, uri: Uri.parse(url));
      // (Not the big original the server sends while it still makes the small copy: that may be kept a minute only.)
      final age = int.tryParse(RegExp(r'max-age=(\d+)').firstMatch(r.headers.value('cache-control') ?? '')?[1] ?? '') ?? 0;
      if (f != null && age >= 3600) unawaited(_write(f, b));
      return b;
    } catch (_) {
      if (old != null) return old;
      rethrow;
    }
  }

  static Future<void> _write(File f, Uint8List b) async {
    try {
      // Written under another name first: nobody reads half a picture. (Signed out meanwhile: not kept.)
      final tmp = File('${f.path}.${identityHashCode(b)}.tmp');
      await tmp.writeAsBytes(b);
      if (_dir == null) {
        await tmp.delete();
        return;
      }
      await tmp.rename(f.path);
      if (++_written % 100 == 0) await _trim();
    } catch (_) {} // (no room, say: it is asked for again next time)
  }

  static Future<void> forget(String url) async {
    try {
      await _file(url)?.delete();
    } catch (_) {}
  }

  /// Over [maxBytes] the oldest go, down to four fifths of it.
  static Future<void> _trim() async {
    final dir = _dir;
    if (dir == null) return;
    try {
      final all = [await for (final f in dir.list()) if (f is File) (f, await f.stat())]..sort((a, b) => a.$2.modified.compareTo(b.$2.modified));
      var size = all.fold(0, (n, x) => n + x.$2.size);
      if (size <= maxBytes) return;
      for (final (f, s) in all) {
        if (size <= maxBytes * 4 ~/ 5) break;
        await f.delete();
        size -= s.size;
      }
    } catch (_) {}
  }

  /// At signing out: the next person finds none of them.
  static Future<void> clear() async {
    final dir = _dir;
    if (dir == null) return;
    _dir = null;
    PaintingBinding.instance.imageCache.clear();
    try {
      await dir.delete(recursive: true);
    } catch (_) {}
    await open();
  }
}

/// A picture of the server from [PictureStore], else from the network.
@immutable
class KeptImage extends ImageProvider<KeptImage> {
  final String url;
  final Map<String, String>? headers;
  const KeptImage(this.url, {this.headers});

  @override
  Future<KeptImage> obtainKey(ImageConfiguration configuration) => SynchronousFuture(this);

  @override
  ImageStreamCompleter loadImage(KeptImage key, ImageDecoderCallback decode) =>
      MultiFrameImageStreamCompleter(codec: _load(decode), scale: 1, debugLabel: url);

  Future<Codec> _load(ImageDecoderCallback decode) async {
    try {
      return await decode(await ImmutableBuffer.fromUint8List(await PictureStore.bytes(url, headers)));
    } catch (_) {
      // As NetworkImage does: a failed one is asked for again next time.
      scheduleMicrotask(() => PaintingBinding.instance.imageCache.evict(this));
      unawaited(PictureStore.forget(url));
      rethrow;
    }
  }

  @override
  bool operator ==(Object other) => other is KeptImage && other.url == url;
  @override
  int get hashCode => url.hashCode;
}

ImageProvider keptPicture(String url, {Map<String, String>? headers}) => PictureStore.keeps(url) ? KeptImage(url, headers: headers) : NetworkImage(url, headers: headers);

/// Image.network, with the server's pictures kept on this device ([PictureStore]).
Image keptImage(String url, {Map<String, String>? headers, BoxFit? fit, AlignmentGeometry alignment = Alignment.center, int? cacheWidth, bool gaplessPlayback = false, String? semanticLabel, ImageErrorWidgetBuilder? errorBuilder, ImageFrameBuilder? frameBuilder}) =>
    Image(
      image: ResizeImage.resizeIfNeeded(cacheWidth, null, keptPicture(url, headers: headers)),
      fit: fit,
      alignment: alignment,
      gaplessPlayback: gaplessPlayback,
      semanticLabel: semanticLabel,
      errorBuilder: errorBuilder,
      frameBuilder: frameBuilder,
    );
