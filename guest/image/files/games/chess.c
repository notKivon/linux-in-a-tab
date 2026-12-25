/* Chess against the computer. This draws the board and knows the rules; the
 * computer's moves come from GNU Chess, over the UCI protocol. */
#include "kit.h"
#include "rules.h"
#include <X11/Xft/Xft.h>
#include <fcntl.h>
#include <signal.h>
#include <unistd.h>

enum { SQUARE = 56, TOP = 78, PAD = 8, MOST = 600, STATUS = 34 };
enum { SIZE = SQUARE * 8 + PAD * 2 };

static struct position positions[MOST + 1];
static struct move moves[MOST], legal[256];
static int played, legal_count;
static int level = 1, player_black, selected = -1, promoting = -1, dragging, drag_x, drag_y;
static const char *result; /* set once the game has ended */
static pid_t engine;
static int to_engine = -1, thinking, ignore; /* ignore: answers to throw away */
static XftDraw *surface;
static Drawable surface_for;
static XftFont *pieces;

static const char *levels[] = {"Easy", "Medium", "Hard"};
static const char *searches[] = {"go depth 1\n", "go depth 4\n", "go movetime 3000\n"};

static struct position *position(void) { return &positions[played]; }

static void tell(const char *s) {
    if (to_engine >= 0 && write(to_engine, s, strlen(s)) < 0) to_engine = -1;
}

static void stop_engine(void) {
    if (engine > 0) kill(-engine, SIGKILL);
}

static void start_engine(void) {
    int in[2], out[2];
    signal(SIGPIPE, SIG_IGN);
    if (pipe(in) || pipe(out)) return;
    if (!(engine = fork())) {
        setpgid(0, 0);
        dup2(in[0], 0), dup2(out[1], 1);
        int nothing = open("/dev/null", O_WRONLY);
        dup2(nothing, 2);
        close(in[0]), close(in[1]), close(out[0]), close(out[1]);
        execlp("gnuchess", "gnuchess", "--uci", (char *)0);
        _exit(1);
    }
    setpgid(engine, engine);
    close(in[0]), close(out[1]);
    to_engine = in[1], fd_watched = out[0];
    fcntl(fd_watched, F_SETFL, O_NONBLOCK);
    fcntl(fd_watched, F_SETFD, FD_CLOEXEC), fcntl(to_engine, F_SETFD, FD_CLOEXEC);
    atexit(stop_engine);
    tell("uci\nsetoption name Hash value 8\nisready\n");
}

static void name_move(struct move m, char *s) {
    s += sprintf(s, "%c%d%c%d", 'a' + m.from % 8, 8 - m.from / 8, 'a' + m.to % 8, 8 - m.to / 8);
    if (m.promote) sprintf(s, "%c", tolower(m.promote));
}

static int same(const struct position *a, const struct position *b) {
    return !memcmp(a->at, b->at, 64) && !memcmp(a->castle, b->castle, 4) && a->black == b->black && a->passed == b->passed;
}

static int too_few_pieces(void) {
    int minor = 0;
    for (int i = 0; i < 64; i++) {
        char c = toupper(position()->at[i]);
        if (c == 'P' || c == 'R' || c == 'Q') return 0;
        minor += c == 'N' || c == 'B';
    }
    return minor < 2;
}

static void ask_engine(void) {
    static char line[MOST * 6 + 64];
    thinking = 1;
    /* On Easy, the computer often plays without looking. */
    if (level == 0 && rand() % 3 == 0) {
        due = now_ms() + 500;
        return;
    }
    char *at = line + sprintf(line, "position startpos moves");
    for (int i = 0; i < played; i++) *at++ = ' ', name_move(moves[i], at), at += strlen(at);
    strcpy(at, "\n");
    tell(line);
    tell(searches[level]);
}

static void next_turn(void) {
    int repeats = 0;
    legal_count = legal_moves(position(), legal);
    for (int i = 0; i < played; i++) repeats += same(&positions[i], position());
    result = 0;
    if (!legal_count) {
        int black = position()->black;
        result = !in_check(position(), black) ? "Stalemate: a draw" : black == player_black ? "Checkmate: you lost" : "Checkmate: you won!";
    } else if (repeats >= 2) {
        result = "Position repeated: a draw";
    } else if (position()->quiet >= 100 || played == MOST) {
        result = "50 moves without progress: a draw";
    } else if (too_few_pieces()) {
        result = "Too few pieces left: a draw";
    }
    selected = promoting = -1, dragging = 0;
    if (!result && position()->black != player_black) ask_engine();
    redraw();
}

static void play(struct move m) {
    positions[played + 1] = *position();
    moves[played++] = m;
    apply(position(), m);
    next_turn();
}

static void tick(void) {
    if (!thinking || due) return;
    thinking = 0;
    play(legal[rand() % legal_count]);
}

static void interrupt(void) {
    if (thinking && !due) tell("stop\n"), ignore++;
    thinking = 0, due = 0;
}

static void reset(void) {
    interrupt();
    tell("ucinewgame\n");
    played = 0;
    set_up(&positions[0]);
    next_turn();
}

static void undo(void) {
    if (!played) return;
    interrupt();
    do played--;
    while (played && position()->black != player_black);
    next_turn();
}

static void engine_says(void) {
    static char line[4096];
    static int length;
    char text[4096];
    int n = read(fd_watched, text, sizeof text);
    if (n == 0) {
        close(fd_watched);
        fd_watched = -1;
        redraw();
    }
    for (int i = 0; i < n; i++) {
        if (text[i] != '\n') {
            if (length < (int)sizeof line - 1) line[length++] = text[i];
            continue;
        }
        line[length] = 0, length = 0;
        if (strncmp(line, "bestmove ", 9)) continue;
        if (ignore) {
            ignore--;
            continue;
        }
        if (!thinking || due) continue;
        thinking = 0;
        struct move m = legal[rand() % legal_count];
        for (int j = 0; j < legal_count; j++) {
            char name[8];
            name_move(legal[j], name);
            if (!strncmp(name, line + 9, strlen(name)) && !isalpha((unsigned char)line[9 + strlen(name)])) m = legal[j];
        }
        play(m);
        return;
    }
}

static int can_move(int from, int to) {
    for (int i = 0; i < legal_count; i++)
        if (legal[i].from == from && legal[i].to == to) return 1;
    return 0;
}

static int my_turn(void) { return !result && !thinking && position()->black == player_black; }

static int square_at(int x, int y) {
    if (!inside(x, y, PAD, TOP, SQUARE * 8, SQUARE * 8)) return -1;
    int s = (y - TOP) / SQUARE * 8 + (x - PAD) / SQUARE;
    return player_black ? 63 - s : s;
}

static void try_move(int to) {
    if (!can_move(selected, to)) return;
    if (toupper(position()->at[selected]) == 'P' && (to < 8 || to > 55)) promoting = to;
    else play((struct move){selected, to, 0});
    redraw();
}

enum { PICK_X = PAD + SQUARE * 2, PICK_Y = TOP + SQUARE * 3 + SQUARE / 2 };

static void press(int x, int y, int b) {
    if (b != 1) return;
    for (int i = 0; i < 3; i++)
        if (inside(x, y, PAD + i * 82, 8, 76, 28)) {
            level = i;
            if (!played || result) reset();
            redraw();
            return;
        }
    if (inside(x, y, PAD, 42, 90, 28)) return reset();
    if (inside(x, y, PAD + 96, 42, 64, 28)) return undo();
    if (inside(x, y, PAD + 166, 42, 100, 28)) {
        player_black = !player_black;
        return reset();
    }
    if (promoting >= 0) {
        int i = (x - PICK_X) / SQUARE;
        if (inside(x, y, PICK_X, PICK_Y, SQUARE * 4, SQUARE)) play((struct move){selected, promoting, "QRBN"[i]});
        else promoting = selected = -1;
        redraw();
        return;
    }
    int s = square_at(x, y);
    if (s < 0 || !my_turn()) return;
    char c = position()->at[s];
    if (c && is_black(c) == player_black) selected = s, dragging = 0, drag_x = x, drag_y = y;
    else if (selected >= 0) try_move(s), dragging = -1;
    redraw();
}

static void motion(int x, int y) {
    if (selected < 0 || dragging < 0 || promoting >= 0) return;
    if (!dragging && abs(x - drag_x) < 8 && abs(y - drag_y) < 8) return;
    dragging = 1, drag_x = x, drag_y = y;
    redraw();
}

static void release(int x, int y) {
    int s = square_at(x, y);
    if (dragging == 1 && selected >= 0 && s >= 0) try_move(s);
    dragging = 0;
    redraw();
}

static void key(KeySym k, int repeat) {
    if (repeat) return;
    if (k == XK_u || k == XK_z || k == XK_BackSpace) undo();
    if (k == XK_n) reset();
}

static void glyph(int code, unsigned long c, int cx, int cy) {
    XftColor colour = {c, {(c >> 16 & 255) * 257, (c >> 8 & 255) * 257, (c & 255) * 257, 0xffff}};
    XGlyphInfo size;
    FcChar32 ch = code;
    XftTextExtents32(dpy, pieces, &ch, 1, &size);
    XftDrawString32(surface, &colour, pieces, cx - size.width / 2 + size.x, cy - size.height / 2 + size.y, &ch, 1);
}

static void draw_piece(char c, int cx, int cy) {
    int kind = strchr("KQRBNP", toupper(c)) - "KQRBNP";
    glyph(0x265a + kind, is_black(c) ? 0x202020 : WHITE, cx, cy);
    if (!is_black(c)) glyph(0x2654 + kind, BLACK, cx, cy);
}

static void draw(void) {
    if (surface_for != page) XftDrawChange(surface, page), surface_for = page;
    fill(GREY, 0, 0, SIZE, game.height);
    for (int i = 0; i < 3; i++) button(PAD + i * 82, 8, 76, 28, levels[i], i == level);
    button(PAD, 42, 90, 28, "New game", 0);
    button(PAD + 96, 42, 64, 28, "Undo", 0);
    button(PAD + 166, 42, 100, 28, player_black ? "Play white" : "Play black", 0);
    struct position *p = position();
    int check = in_check(p, p->black);
    for (int s = 0; s < 64; s++) {
        int v = player_black ? 63 - s : s, x = PAD + v % 8 * SQUARE, y = TOP + v / 8 * SQUARE;
        int last = played && (moves[played - 1].from == s || moves[played - 1].to == s);
        int light = (s % 8 + s / 8) % 2 == 0;
        unsigned long c = light ? 0xf0d9b5 : 0xb58863;
        if (last) c = light ? 0xf0e080 : 0xc8b040;
        if (s == selected) c = 0x80c060;
        if (check && p->at[s] == (p->black ? 'k' : 'K')) c = 0xf07060;
        fill(c, x, y, SQUARE, SQUARE);
        if (selected >= 0 && can_move(selected, s)) {
            int r = p->at[s] ? 24 : 9;
            XSetForeground(dpy, gc, 0x60a040);
            XSetLineAttributes(dpy, gc, 4, LineSolid, CapButt, JoinMiter);
            if (p->at[s]) XDrawArc(dpy, page, gc, x + SQUARE / 2 - r, y + SQUARE / 2 - r, r * 2, r * 2, 0, 360 * 64);
            else XFillArc(dpy, page, gc, x + SQUARE / 2 - r, y + SQUARE / 2 - r, r * 2, r * 2, 0, 360 * 64);
            XSetLineAttributes(dpy, gc, 0, LineSolid, CapButt, JoinMiter);
        }
        if (p->at[s] && !(dragging == 1 && s == selected)) draw_piece(p->at[s], x + SQUARE / 2, y + SQUARE / 2);
    }
    if (dragging == 1 && selected >= 0) draw_piece(p->at[selected], drag_x, drag_y);
    if (promoting >= 0)
        for (int i = 0; i < 4; i++) {
            bevel(PICK_X + i * SQUARE, PICK_Y, SQUARE, SQUARE, 0);
            draw_piece(player_black ? "qrbn"[i] : "QRBN"[i], PICK_X + i * SQUARE + SQUARE / 2, PICK_Y + SQUARE / 2);
        }
    const char *status = result ? result : fd_watched < 0 ? "The computer player stopped working"
        : thinking ? "Thinking..." : check ? "Check! Your move" : "Your move";
    text(BLACK, 16, SIZE / 2, TOP + SQUARE * 8 + STATUS / 2 + 2, status);
}

int main(void) {
    game.name = "chess", game.title = "Chess", game.width = SIZE, game.height = TOP + SQUARE * 8 + STATUS;
    game.draw = draw, game.press = press, game.motion = motion, game.release = release;
    game.key = key, game.tick = tick;
    start_engine();
    fd_ready = engine_says;
    open_window();
    pieces = XftFontOpen(dpy, 0, XFT_FAMILY, XftTypeString, "DejaVu Sans", XFT_PIXEL_SIZE, XftTypeDouble, 50.0, (char *)0);
    surface = XftDrawCreate(dpy, page, DefaultVisual(dpy, 0), DefaultColormap(dpy, 0));
    surface_for = page;
    reset();
    run();
}
