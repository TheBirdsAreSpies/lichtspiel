import 'dart:io';
import 'package:material_ui/material_ui.dart';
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

/// Every text field of the app made passable for a TV remote (put around the whole app, in MaterialApp's
/// builder), as [TvField] does for one: a field reached with the arrows does not open the keyboard (Android
/// would open it at once, and the keyboard then takes the remote's keys, so nothing below could be reached);
/// OK opens it, ▲ / ▼ leave the field again (in a field of several lines while typing, they move in the text).
/// A field that takes the focus by itself (a dialog to type a name, a PIN …) opens the keyboard as before.
/// Elsewhere than on a TV it only passes its child through.
class TvKeys extends StatefulWidget {
  final Widget child;
  const TvKeys({super.key, required this.child});
  @override
  State<TvKeys> createState() => _TvKeysState();
}

class _TvKeysState extends State<TvKeys> {
  static final _arrows = {LogicalKeyboardKey.arrowUp, LogicalKeyboardKey.arrowDown, LogicalKeyboardKey.arrowLeft, LogicalKeyboardKey.arrowRight};
  DateTime arrowAt = DateTime(0); // when an arrow was last pressed (whoever handled it)
  bool editing = false; // the keyboard is meant to be open for the focused field
  FocusNode? last; // the text field in focus last

  @override
  void initState() {
    super.initState();
    if (!onTv) return;
    HardwareKeyboard.instance.addHandler(_saw);
    FocusManager.instance.addListener(_moved);
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_saw);
    FocusManager.instance.removeListener(_moved);
    super.dispose();
  }

  /// Only looks: an arrow, wherever it goes.
  bool _saw(KeyEvent e) {
    if (e is KeyDownEvent && _arrows.contains(e.logicalKey)) arrowAt = DateTime.now();
    return false;
  }

  EditableTextState? get _field => FocusManager.instance.primaryFocus?.context?.findAncestorStateOfType<EditableTextState>();

  void _hide() {
    SystemChannels.textInput.invokeMethod('TextInput.hide');
    // (Again once the field has asked for the keyboard, whichever of the two came first.)
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!editing && _field != null) SystemChannels.textInput.invokeMethod('TextInput.hide');
    });
  }

  void _moved() {
    final f = _field;
    final now = FocusManager.instance.primaryFocus;
    // "Done" / "Next" on the keyboard lets go of the field and leaves nothing focused, so the next arrow
    // would start at the top of the page: the remote stays on the field instead.
    if (f == null && (now == null || now is FocusScopeNode)) {
      final l = last;
      last = null;
      editing = false;
      if (l != null && l.context != null && l.context!.mounted && l.canRequestFocus) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          final p = FocusManager.instance.primaryFocus;
          if ((p == null || p is FocusScopeNode) && l.context != null && l.context!.mounted) l.requestFocus();
        });
      }
      return;
    }
    last = f == null ? null : now;
    if (f == null || f.widget.readOnly) {
      editing = false;
      return;
    }
    if (DateTime.now().difference(arrowAt) < const Duration(milliseconds: 600)) {
      editing = false;
      _hide();
    } else {
      editing = true;
    }
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    final f = _field;
    if (f == null || f.widget.readOnly) return KeyEventResult.ignored;
    final k = e.logicalKey;
    if ((k == LogicalKeyboardKey.arrowUp || k == LogicalKeyboardKey.arrowDown) && !(editing && f.widget.maxLines != 1)) {
      editing = false;
      _hide();
      FocusManager.instance.primaryFocus?.focusInDirection(k == LogicalKeyboardKey.arrowUp ? TraversalDirection.up : TraversalDirection.down);
      return KeyEventResult.handled;
    }
    final ok = k == LogicalKeyboardKey.select || k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter || k == LogicalKeyboardKey.gameButtonA;
    if (ok && !editing) {
      editing = true;
      f.requestKeyboard();
      SystemChannels.textInput.invokeMethod('TextInput.show'); // (the field's link to the keyboard is open already)
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) => onTv ? Focus(canRequestFocus: false, skipTraversal: true, onKeyEvent: _key, child: widget.child) : widget.child;
}
