/* Minesweeper. Right-click to flag, or turn on Flag and tap. Click an open
 * number with enough flags around it to open the rest of its neighbours. */
#include "kit.h"

enum { CELL = 24, TOP = 104, PAD = 8, MAX_W = 30, MAX_H = 16, MIN_WIDTH = 264 };

static const struct { const char *name, *file; int w, h, mines; } levels[] = {
    {"Easy", "mines-easy", 9, 9, 10}, {"Medium", "mines-medium", 16, 16, 40}, {"Hard", "mines-hard", 30, 16, 99},
};
static int level, W, H, MINES, left; /* left: where the board starts */
static char mine[MAX_H][MAX_W], open_[MAX_H][MAX_W], flag[MAX_H][MAX_W];
static int state, opened, flags, flagging, best, record; /* state: 0 new, 1 playing, 2 lost, 3 won */
static long long started, ended;

static int count(char what[MAX_H][MAX_W], int y, int x) {
    int n = 0;
    for (int j = y - 1; j <= y + 1; j++)
        for (int i = x - 1; i <= x + 1; i++)
            if (j >= 0 && j < H && i >= 0 && i < W) n += what[j][i];
    return n;
}

static int seconds(void) {
    int s = state == 0 ? 0 : ((state == 1 ? now_ms() : ended) - started) / 1000;
    return s > 999 ? 999 : s;
}

static void reset(void) {
    memset(mine, 0, sizeof mine);
    memset(open_, 0, sizeof open_);
    memset(flag, 0, sizeof flag);
    state = opened = flags = record = 0, due = 0;
    redraw();
}

static void set_level(int n) {
    level = n;
    W = levels[n].w, H = levels[n].h, MINES = levels[n].mines;
    int width = W * CELL + PAD * 2;
    if (width < MIN_WIDTH) width = MIN_WIDTH;
    left = (width - W * CELL) / 2;
    best = load_score(levels[n].file);
    reset();
    if (dpy) fit_window(width, H * CELL + TOP + PAD);
    else game.width = width, game.height = H * CELL + TOP + PAD;
}

static void reveal(int y, int x) {
    if (y < 0 || y >= H || x < 0 || x >= W || open_[y][x] || flag[y][x]) return;
    open_[y][x] = 1;
    if (mine[y][x]) {
        state = 2;
        return;
    }
    opened++;
    if (count(mine, y, x) == 0)
        for (int j = -1; j <= 1; j++)
            for (int i = -1; i <= 1; i++) reveal(y + j, x + i);
}

static void click(int y, int x, int button) {
    if (state > 1) return;
    if (open_[y][x]) {
        if (button == 3 || count(flag, y, x) != count(mine, y, x)) return;
        for (int j = -1; j <= 1; j++)
            for (int i = -1; i <= 1; i++) reveal(y + j, x + i);
    } else if (button == 3 || flagging) {
        flag[y][x] ^= 1;
        flags += flag[y][x] ? 1 : -1;
    } else {
        if (state == 0) {
            for (int n = 0; n < MINES;) {
                int j = rand() % H, i = rand() % W;
                if (mine[j][i] || (abs(j - y) < 2 && abs(i - x) < 2)) continue;
                mine[j][i] = 1;
                n++;
            }
            started = now_ms(), due = started + 1000;
            state = 1;
        }
        reveal(y, x);
    }
    if (state == 1 && opened == W * H - MINES) state = 3;
    if (state > 1) ended = now_ms(), due = 0;
    if (state == 3 && (!best || seconds() < best)) {
        best = seconds() ? seconds() : 1, record = 1;
        save_score(levels[level].file, best);
    }
    redraw();
}

static int level_x(int i) { return game.width / 2 - 38 + (i - 1) * 82; }

static void press(int px, int py, int button) {
    int mid = game.width / 2;
    if (py >= TOP) {
        int x = (px - left) / CELL, y = (py - TOP) / CELL;
        if (px >= left && x < W && y < H) click(y, x, button);
        return;
    }
    if (button != 1) return;
    for (int i = 0; i < 3; i++)
        if (inside(px, py, level_x(i), 8, 76, 28)) return set_level(i);
    if (inside(px, py, mid - 86, 42, 104, 30)) reset();
    if (inside(px, py, mid + 24, 42, 62, 30)) flagging ^= 1, redraw();
}

static void key(KeySym k, int repeat) {
    if (repeat) return;
    if (k == XK_f) flagging ^= 1, redraw();
    if (k == XK_n || (k == XK_Return && state > 1)) reset();
}

static void tick(void) {
    if (state == 1) due = now_ms() + 1000;
    redraw();
}

static void draw_cell(int y, int x) {
    static const unsigned long numbers[9] = {0, 0x0000ff, 0x006400, 0xff0000, 0x000080, 0xb03060, 0x008b8b, 0, 0x666666};
    int px = left + x * CELL, py = TOP + y * CELL;
    int show = open_[y][x] || (state == 2 && mine[y][x] && !flag[y][x]);
    if (!show) {
        bevel(px, py, CELL, CELL, 0);
        if (flag[y][x]) {
            fill(BLACK, px + 11, py + 6, 2, 12);
            fill(RED, px + 5, py + 6, 7, 6);
            if (state == 2 && !mine[y][x]) text(BLACK, 24, px + CELL / 2, py + CELL / 2, "X");
        }
        return;
    }
    fill(open_[y][x] && mine[y][x] ? RED : GREY, px + 1, py + 1, CELL - 1, CELL - 1);
    if (mine[y][x]) {
        XSetForeground(dpy, gc, BLACK);
        XFillArc(dpy, page, gc, px + 6, py + 6, 13, 13, 0, 360 * 64);
        return;
    }
    int n = count(mine, y, x);
    if (n) text(numbers[n], 16, px + CELL / 2, py + CELL / 2, (char[2]){'0' + n, 0});
}

static void draw(void) {
    char s[64];
    int mid = game.width / 2;
    fill(GREY, 0, 0, game.width, game.height);
    for (int i = 0; i < 3; i++) button(level_x(i), 8, 76, 28, levels[i].name, i == level);
    button(mid - 86, 42, 104, 30, state == 2 ? "Try again" : state == 3 ? record ? "Best time!" : "You won!" : "New game", 0);
    button(mid + 24, 42, 62, 30, "Flag", flagging);
    snprintf(s, sizeof s, "Mines %d", MINES - flags);
    text_at(BLACK, 16, mid - 122, 88, s);
    snprintf(s, sizeof s, "Time %d", seconds());
    text(BLACK, 16, mid + 4, 88, s);
    if (best) snprintf(s, sizeof s, "Best %d", best);
    else strcpy(s, "Best -");
    text_at(BLACK, 16, mid + 122 - strlen(s) * 8, 88, s);
    fill(DARK, left, TOP, W * CELL, H * CELL);
    for (int y = 0; y < H; y++)
        for (int x = 0; x < W; x++) draw_cell(y, x);
}

#ifndef TEST
int main(void) {
    game.name = "mines", game.title = "Minesweeper";
    game.draw = draw, game.press = press, game.key = key, game.tick = tick;
    set_level(1);
    open_window();
    run();
}
#endif
