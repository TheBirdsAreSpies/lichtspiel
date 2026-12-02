import 'dart:io';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

/// Whether the app runs on a TV (Fire TV, Android TV), found out once by [detectTv] before the app starts.
bool onTv = false;

Future<void> detectTv() async {
  if (!Platform.isAndroid) return;
  try {
    final m = await const MethodChannel('lichtspiel/device').invokeMapMethod<String, String>('info');
    onTv = (m?['product'] ?? 'Android') != 'Android';
  } catch (_) {}
}

/// A text field that a TV remote can pass: on a TV, reaching it with ▲/▼ only marks it; OK opens the
/// keyboard, and ▲/▼ leave it again (Android would otherwise open the keyboard as soon as it is reached, and
/// the keyboard then takes the remote's keys). Elsewhere [builder]'s field is used as it is.
class TvField extends StatefulWidget {
  /// Builds the field with this focus node and readOnly: a TextField(focusNode: focus, readOnly: readOnly, …).
  final Widget Function(FocusNode focus, bool readOnly) builder;
  final FocusNode? focusNode;
  const TvField({super.key, required this.builder, this.focusNode});
  @override
  State<TvField> createState() => _TvFieldState();
}

class _TvFieldState extends State<TvField> {
  FocusNode? _own;
  FocusNode get focus => widget.focusNode ?? (_own ??= FocusNode());
  bool editing = false;

  @override
  void initState() {
    super.initState();
    focus.addListener(_focusChanged);
  }

  @override
  void didUpdateWidget(TvField old) {
    super.didUpdateWidget(old);
    final was = old.focusNode ?? _own;
    if (was != null && was != focus) {
      was.removeListener(_focusChanged);
      focus.addListener(_focusChanged);
    }
  }

  @override
  void dispose() {
    focus.removeListener(_focusChanged);
    _own?.dispose();
    super.dispose();
  }

  void _focusChanged() {
    if (focus.hasFocus || !editing) return;
    setState(() => editing = false);
    // "Done" on the keyboard lets go of the field and leaves nothing focused: stay on the field for the remote.
    final now = FocusManager.instance.primaryFocus;
    if (now == null || now is FocusScopeNode) focus.requestFocus();
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is KeyUpEvent || !focus.hasFocus) return KeyEventResult.ignored;
    final k = e.logicalKey;
    if (k == LogicalKeyboardKey.arrowUp || k == LogicalKeyboardKey.arrowDown) {
      if (editing) setState(() => editing = false);
      focus.focusInDirection(k == LogicalKeyboardKey.arrowUp ? TraversalDirection.up : TraversalDirection.down);
      return KeyEventResult.handled;
    }
    final ok = k == LogicalKeyboardKey.select || k == LogicalKeyboardKey.gameButtonA;
    if (!editing && (ok || k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter)) {
      setState(() => editing = true); // the field opens the keyboard once it is no longer read-only
      return KeyEventResult.handled;
    }
    if (editing && ok) {
      SystemChannels.textInput.invokeMethod('TextInput.show'); // the keyboard was closed with Back
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    if (!onTv) return widget.builder(focus, false);
    return Focus(canRequestFocus: false, skipTraversal: true, onKeyEvent: _key, child: widget.builder(focus, !editing));
  }
}
