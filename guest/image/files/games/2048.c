/* 2048. Arrow keys or WASD to slide the tiles, or swipe. */
#include "kit.h"

enum { N = 4, TILE = 88, GAP = 8, TOP = 48, PAD = 8, SLIDE_MS = 90 };

static struct state { int tile[N][N], score; } now, before;
static struct { int from, to, value; } slides[N * N]; /* tiles on the move */
static int sliding, best, can_undo, fresh = -1, told, over, moved_by_touch;
static long long started;

static void add_tile(void) {
    int empty[N * N], n = 0;
    for (int i = 0; i < N * N; i++)
        if (!now.tile[i / N][i % N]) empty[n++] = i;
    if (!n) return;
    fresh = empty[rand() % n];
    now.tile[fresh / N][fresh % N] = rand() % 10 ? 2 : 4;
}

static int stuck(void) {
    for (int y = 0; y < N; y++)
        for (int x = 0; x < N; x++) {
            int v = now.tile[y][x];
            if (!v || (x + 1 < N && now.tile[y][x + 1] == v) || (y + 1 < N && now.tile[y + 1][x] == v)) return 0;
        }
    return 1;
}

static int highest(void) {
    int most = 0;
    for (int i = 0; i < N * N; i++)
        if (now.tile[i / N][i % N] > most) most = now.tile[i / N][i % N];
    return most;
}

static void reset(void) {
    memset(&now, 0, sizeof now);
    sliding = can_undo = over = told = 0;
    add_tile();
    add_tile();
    redraw();
}

static void finish_slide(void) {
    if (!sliding) return;
    sliding = 0, due = 0;
    add_tile();
    over = stuck();
    if (now.score > best) best = now.score, save_score("2048", best);
    if (highest() >= 2048 && !told) told = 1;
    redraw();
}

static void tick(void) {
    if (!sliding) return;
    if (now_ms() - started >= SLIDE_MS) return finish_slide();
    due = now_ms() + 15;
    redraw();
}

/* Each line of four is read from the side the tiles move towards. */
static void slide(KeySym k) {
    finish_slide();
    if (told == 1) told = 2, redraw();
    if (over) return;
    struct state old = now, next = {.score = now.score};
    int n = 0, changed = 0;
    for (int line = 0; line < N; line++) {
        int at = 0, last = 0;
        for (int i = 0; i < N; i++) {
            int along = k == XK_Right || k == XK_Down ? N - 1 - i : i;
            int from = k == XK_Left || k == XK_Right ? line * N + along : along * N + line;
            int v = now.tile[from / N][from % N];
            if (!v) continue;
            int merges = v == last;
            if (merges) at--;
            int end = k == XK_Right || k == XK_Down ? N - 1 - at : at;
            int to = k == XK_Left || k == XK_Right ? line * N + end : end * N + line;
            next.tile[to / N][to % N] = merges ? v * 2 : v;
            if (merges) next.score += v * 2;
            last = merges ? 0 : v;
            at++;
            slides[n].from = from, slides[n].to = to, slides[n].value = v, n++;
            changed |= from != to;
        }
    }
    if (!changed) return;
    before = old, can_undo = 1;
    now = next;
    sliding = n, fresh = -1;
    started = now_ms(), due = started + 15;
    redraw();
}

static void key(KeySym k, int repeat) {
    if (k == XK_w) k = XK_Up;
    if (k == XK_a) k = XK_Left;
    if (k == XK_s) k = XK_Down;
    if (k == XK_d) k = XK_Right;
    if (k == XK_Up || k == XK_Down || k == XK_Left || k == XK_Right) {
        if (!repeat) slide(k);
    } else if (k == XK_Return && over) {
        reset();
    }
}

static void press(int x, int y, int b) {
    swipe_from(x, y);
    moved_by_touch = 0;
    if (b != 1) return;
    if (inside(x, y, PAD, 8, 88, 30)) reset();
    if (inside(x, y, PAD + 96, 8, 64, 30) && can_undo) {
        finish_slide();
        now = before, can_undo = over = 0, fresh = -1;
        redraw();
    }
}

static void motion(int x, int y) {
    if (moved_by_touch || swipe_y < TOP) return;
    KeySym k = swipe(x, y, 28);
    if (k) moved_by_touch = 1, slide(k);
}

static void draw_tile(int px, int py, int v) {
    static const unsigned long colours[] = {
        0xeee4da, 0xede0c8, 0xf2b179, 0xf59563, 0xf67c5f, 0xf65e3b,
        0xedcf72, 0xedcc61, 0xedc850, 0xedc53f, 0xedc22e, 0x3c3a32,
    };
    int i = 0;
    while (2 << i < v && i < 11) i++;
    char s[12];
    snprintf(s, sizeof s, "%d", v);
    fill(WHITE, px, py, TILE, TILE);
    fill(DARK, px + 2, py + 2, TILE - 2, TILE - 2);
    fill(colours[i], px + 2, py + 2, TILE - 4, TILE - 4);
    text(v < 8 ? 0x776e65 : WHITE, v < 10000 ? 32 : 24, px + TILE / 2, py + TILE / 2, s);
}

static int place(int i) { return GAP + i * (TILE + GAP); }

static void draw(void) {
    char s[32];
    fill(GREY, 0, 0, game.width, game.height);
    button(PAD, 8, 88, 30, "New game", 0);
    button(PAD + 96, 8, 64, 30, "Undo", 0);
    if (!can_undo) text(DARK, 16, PAD + 128, 23, "Undo");
    snprintf(s, sizeof s, "Score %d", now.score);
    text_at(BLACK, 16, game.width - PAD - strlen(s) * 8, 15, s);
    snprintf(s, sizeof s, "Best %d", best);
    text_at(BLACK, 16, game.width - PAD - strlen(s) * 8, 33, s);
    fill(0xa09080, PAD, TOP, place(N), place(N));
    for (int i = 0; i < N * N; i++) {
        int x = PAD + place(i % N), y = TOP + place(i / N), v = now.tile[i / N][i % N];
        fill(0xb8a898, x, y, TILE, TILE);
        if (v && !sliding) {
            draw_tile(x, y, v);
            if (i == fresh)
                for (int j = 0; j < 2; j++) XSetForeground(dpy, gc, 0x776e65), XDrawRectangle(dpy, page, gc, x + j, y + j, TILE - 1 - j * 2, TILE - 1 - j * 2);
        }
    }
    if (sliding) {
        double t = (double)(now_ms() - started) / SLIDE_MS;
        if (t > 1) t = 1;
        for (int i = 0; i < sliding; i++) {
            int a = slides[i].from, b = slides[i].to;
            draw_tile(PAD + place(a % N) + (int)((b % N - a % N) * (TILE + GAP) * t),
                      TOP + place(a / N) + (int)((b / N - a / N) * (TILE + GAP) * t), slides[i].value);
        }
    }
    int cx = game.width / 2, cy = TOP + place(N) / 2;
    if (over) banner(cx, cy, "No moves left", "Undo, or start a new game");
    else if (told == 1 && !sliding) banner(cx, cy, "You made 2048!", "Keep going");
}

int main(void) {
    game.name = "2048", game.title = "2048";
    game.width = N * (TILE + GAP) + GAP + PAD * 2, game.height = TOP + N * (TILE + GAP) + GAP + PAD;
    game.draw = draw, game.press = press, game.motion = motion, game.key = key, game.tick = tick;
    open_window();
    best = load_score("2048");
    reset();
    run();
}
