import 'dart:async';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';
import '../clock.dart';
import '../theme.dart';
import 'player_clock.dart';
import 'tv_focus.dart';

bool isOkKey(LogicalKeyboardKey k) =>
    k == LogicalKeyboardKey.select || k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter || k == LogicalKeyboardKey.gameButtonA;

/// A round button over the seek bar.
class TvButton {
  final IconData icon;
  final String label;
  final VoidCallback onTap;
  const TvButton(this.icon, this.label, this.onTap);
}

/// A card in a row below the seek bar (a chapter, an episode).
class TvCard {
  final String image, title, sub;
  final VoidCallback onTap;
  const TvCard({required this.image, required this.title, required this.sub, required this.onTap});
}

/// A row of cards below the seek bar; [now] is the one playing (the remote starts there), -1 for none.
class TvCards {
  final String title;
  final List<TvCard> cards;
  final int now;
  const TvCards(this.title, this.cards, {this.now = -1});
}

/// The player's controls on a TV, laid out as Plex's: the title and the clock at the top, the buttons over the
/// seek bar, and below it rows of pictures (the chapters, the episodes that follow) that peek in at the bottom.
/// ▲ / ▼ go from one to the next; they start on the seek bar, where OK pauses and ◀ / ▶ are left to the player
/// (they jump and scan). They go by themselves after a while, unless the video is paused ([onHide]).
class TvControls extends StatefulWidget {
  final Player player;
  final FocusNode bar; // the seek bar's (the player looks whether the remote is on it)
  final Widget title;
  final String info; // the line under the title
  final (String, VoidCallback)? skip; // "Skip intro" and the like, left of the buttons
  final List<TvButton> buttons;
  final List<TvCards> rows;
  final List<int> marks; // where the chapters start (ms)
  final Map<String, String>? headers; // for the pictures
  final VoidCallback onHide;
  const TvControls({
    super.key,
    required this.player,
    required this.bar,
    required this.title,
    required this.info,
    required this.skip,
    required this.buttons,
    required this.rows,
    required this.marks,
    required this.headers,
    required this.onHide,
  });
  @override
  State<TvControls> createState() => _TvControlsState();
}

class _TvControlsState extends State<TvControls> {
  static const _side = 48.0, _cardW = 190.0, _gap = 14.0, _rowH = 202.0, _peek = 58.0;
  static const _buttonsRow = 0, _barRow = 1, _firstCards = 2;

  int row = _barRow;
  Timer? timer;
  final buttons = FocusScopeNode();
  final firstButton = FocusNode();
  final scopes = <int, FocusScopeNode>{};
  final scrolls = <int, ScrollController>{};
  final nodes = <(int, int), FocusNode>{}; // a card's (row, place)

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) widget.bar.requestFocus();
    });
    poke();
  }

  @override
  void dispose() {
    timer?.cancel();
    buttons.dispose();
    firstButton.dispose();
    for (final x in [...scopes.values, ...nodes.values]) {
      x.dispose();
    }
    for (final x in scrolls.values) {
      x.dispose();
    }
    super.dispose();
  }

  /// Somebody is there: the controls stay for a while more.
  void poke() {
    timer?.cancel();
    timer = Timer(const Duration(seconds: 6), () {
      if (!mounted) return;
      // Not while paused, nor under an open menu.
      if (!widget.player.state.playing || ModalRoute.of(context)?.isCurrent == false) return poke();
      widget.onHide();
    });
  }

  void go(int to) {
    if (to < _buttonsRow || to >= _firstCards + widget.rows.length) return;
    setState(() => row = to);
    if (to == _barRow) {
      widget.bar.requestFocus();
    } else if (to == _buttonsRow) {
      (buttons.focusedChild ?? firstButton).requestFocus();
    } else {
      final i = to - _firstCards;
      final was = scopes[i]?.focusedChild;
      if (was != null) return was.requestFocus();
      final at = widget.rows[i].now < 0 ? 0 : widget.rows[i].now;
      final c = scrolls[i];
      if (c != null && c.hasClients) c.jumpTo((at * (_cardW + _gap)).clamp(0.0, c.position.maxScrollExtent));
      // (Once the list has built the card there.)
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && row == to) nodes[(i, at)]?.requestFocus();
      });
    }
  }

  KeyEventResult key(FocusNode _, KeyEvent e) {
    poke();
    final k = e.logicalKey;
    final up = k == LogicalKeyboardKey.arrowUp, down = k == LogicalKeyboardKey.arrowDown;
    if (up || down) {
      if (e is KeyDownEvent) go(row + (up ? -1 : 1));
      return KeyEventResult.handled;
    }
    if (isOkKey(k) && widget.bar.hasPrimaryFocus) {
      if (e is KeyDownEvent) widget.player.playOrPause();
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  Widget top(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(_side, 28, _side - 8, 0),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              widget.title,
              const SizedBox(height: 6),
              Text(widget.info, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 14, color: Colors.white)),
            ]),
          ),
          const SizedBox(width: 24),
          Column(crossAxisAlignment: CrossAxisAlignment.end, children: [
            PlayerClock(player: widget.player),
            const SizedBox(height: 2),
            Padding(padding: const EdgeInsets.only(right: 8), child: PlayerClock(player: widget.player, ends: true)),
          ]),
        ]),
      );

  Widget buttonRow() => Padding(
        padding: const EdgeInsets.symmetric(horizontal: _side),
        child: FocusScope(
          node: buttons,
          child: Row(children: [
            if (widget.skip case (final label, final act)?) FilledButton(onPressed: act, child: Text(label)),
            const Spacer(),
            for (final (i, b) in widget.buttons.indexed)
              Padding(
                padding: const EdgeInsets.only(left: 12),
                child: IconButton(focusNode: i == 0 ? firstButton : null, tooltip: b.label, iconSize: 26, color: Colors.white, icon: Icon(b.icon), onPressed: b.onTap),
              ),
          ]),
        ),
      );

  Widget seekBar(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: _side),
        child: StreamBuilder<Duration>(
          stream: widget.player.stream.position,
          builder: (context, _) {
            final st = widget.player.state;
            final pos = st.position.inMilliseconds, dur = st.duration.inMilliseconds;
            const style = TextStyle(fontSize: 16, color: Colors.white);
            return Column(children: [
              TvOwnFocus(
                child: Focus(
                  focusNode: widget.bar,
                  child: ListenableBuilder(
                    listenable: widget.bar,
                    builder: (context, _) => CustomPaint(
                      size: const Size(double.infinity, 20),
                      painter: _Bar(
                        at: dur > 0 ? pos / dur : 0,
                        buffered: dur > 0 ? st.buffer.inMilliseconds / dur : 0,
                        marks: [if (dur > 0) for (final m in widget.marks) m / dur],
                        focused: widget.bar.hasFocus,
                        color: context.accent,
                      ),
                    ),
                  ),
                ),
              ),
              const SizedBox(height: 4),
              Row(children: [
                StreamBuilder<bool>(
                  stream: widget.player.stream.playing,
                  initialData: st.playing,
                  builder: (_, s) => s.data == false ? const Padding(padding: EdgeInsets.only(right: 6), child: Icon(Icons.pause, size: 18, color: Colors.white)) : const SizedBox.shrink(),
                ),
                Text(fmtClock(pos), style: style),
                const Spacer(),
                if (dur > 0) Text('-${fmtClock((dur - pos).clamp(0, dur))}', style: style),
              ]),
            ]);
          },
        ),
      );

  Widget cards(int i, TvCards r) => SizedBox(
        height: _rowH,
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(_side, 4, _side, 6),
            child: Text(r.title, style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600, color: Colors.white)),
          ),
          Expanded(
            child: FocusScope(
              node: scopes.putIfAbsent(i, FocusScopeNode.new),
              child: ListView.builder(
                controller: scrolls.putIfAbsent(i, ScrollController.new),
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.symmetric(horizontal: _side, vertical: 4),
                itemExtent: _cardW + _gap,
                itemCount: r.cards.length,
                itemBuilder: (context, n) {
                  final c = r.cards[n];
                  return Align(
                    alignment: Alignment.topLeft,
                    child: SizedBox(
                      width: _cardW,
                      child: InkWell(
                        focusNode: nodes.putIfAbsent((i, n), FocusNode.new),
                        onTap: () {
                          go(_barRow);
                          c.onTap();
                        },
                        child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                          AspectRatio(
                            aspectRatio: 16 / 9,
                            child: ClipRRect(
                              borderRadius: BorderRadius.circular(8),
                              child: Image.network(c.image, headers: widget.headers, fit: BoxFit.cover, cacheWidth: 400, errorBuilder: (_, _, _) => const ColoredBox(color: Colors.white12)),
                            ),
                          ),
                          const SizedBox(height: 4),
                          Text(c.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(fontSize: 13, color: n == r.now ? context.accent : Colors.white)),
                          Text(c.sub, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12, color: Colors.white60)),
                        ]),
                      ),
                    ),
                  );
                },
              ),
            ),
          ),
        ]),
      );

  @override
  Widget build(BuildContext context) {
    final rows = widget.rows;
    final open = row < _firstCards ? _peek : _rowH * (row - _firstCards + 1) + 12;
    return Focus(
      canRequestFocus: false,
      skipTraversal: true,
      onKeyEvent: key,
      child: Material(
        type: MaterialType.transparency,
        child: ClipRect(
          child: Stack(children: [
            Positioned.fill(
              // (Darker behind the rows of cards.)
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 200),
                decoration: BoxDecoration(
                  gradient: LinearGradient(
                    begin: Alignment.topCenter,
                    end: Alignment.bottomCenter,
                    colors: row < _firstCards ? const [Color(0xB3000000), Color(0x00000000), Color(0x00000000), Color(0xD9000000)] : const [Color(0xB3000000), Color(0x99000000), Color(0xB3000000), Color(0xE6000000)],
                    stops: const [0, .35, .5, 1],
                  ),
                ),
              ),
            ),
            // (Both rows open reach up to the title on a TV.)
            if (row <= _firstCards) Positioned(left: 0, right: 0, top: 0, child: top(context)),
            AnimatedPositioned(
              duration: const Duration(milliseconds: 200),
              curve: Curves.easeOut,
              left: 0,
              right: 0,
              bottom: rows.isEmpty ? 24 : open - rows.length * _rowH,
              child: Column(mainAxisSize: MainAxisSize.min, children: [
                buttonRow(),
                const SizedBox(height: 4),
                seekBar(context),
                const SizedBox(height: 4),
                for (final (i, r) in rows.indexed) cards(i, r),
              ]),
            ),
          ]),
        ),
      ),
    );
  }
}

class _Bar extends CustomPainter {
  final double at, buffered;
  final List<double> marks;
  final bool focused;
  final Color color;
  _Bar({required this.at, required this.buffered, required this.marks, required this.focused, required this.color});

  @override
  void paint(Canvas canvas, Size size) {
    final y = size.height / 2, h = focused ? 6.0 : 4.0;
    void line(double to, Color c) => canvas.drawRRect(
        RRect.fromLTRBR(0, y - h / 2, size.width * to.clamp(0.0, 1.0), y + h / 2, Radius.circular(h / 2)), Paint()..color = c);
    line(1, const Color(0x59FFFFFF));
    line(buffered, const Color(0x59FFFFFF));
    line(at, color);
    for (final m in marks) {
      if (m > 0 && m < 1) canvas.drawRect(Rect.fromCenter(center: Offset(size.width * m, y), width: 2, height: h), Paint()..color = const Color(0xCC000000));
    }
    final knob = Offset(size.width * at.clamp(0.0, 1.0), y);
    if (focused) canvas.drawCircle(knob, 10, Paint()..color = color);
    canvas.drawCircle(knob, focused ? 8 : 5, Paint()..color = Colors.white);
  }

  @override
  bool shouldRepaint(_Bar old) => old.at != at || old.buffered != buffered || old.focused != focused || old.color != color || old.marks.length != marks.length;
}
