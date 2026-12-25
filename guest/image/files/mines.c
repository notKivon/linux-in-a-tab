/* Minesweeper, drawn with plain Xlib. */
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { CELL = 24, TOP = 76, PAD = 8, MAX_W = 30, MAX_H = 16 };
enum { LEVEL_Y = 8, LEVEL_W = 76, LEVEL_H = 26, LEVEL_STEP = 82, MIN_WIDTH = 264 };

static const struct { const char *name; int w, h, mines; } levels[] = {
    {"Easy", 9, 9, 10}, {"Medium", 16, 16, 40}, {"Hard", 30, 16, 99},
};
static int level, W, H, MINES, WIDTH, HEIGHT, left; /* left: where the board starts */

static Display *dpy;
static Window win;
static GC gc;
static XFontStruct *font;
static unsigned long grey, light, dark, white, black, red, numbers[9];
static char mine[MAX_H][MAX_W], open_[MAX_H][MAX_W], flag[MAX_H][MAX_W];
static int state, opened, flags; /* state: 0 new, 1 playing, 2 lost, 3 won */
static time_t started, ended;

static unsigned long color(const char *name) {
    XColor c, exact;
    XAllocNamedColor(dpy, DefaultColormap(dpy, 0), name, &c, &exact);
    return c.pixel;
}

static int around(int y, int x) {
    int n = 0;
    for (int j = y - 1; j <= y + 1; j++)
        for (int i = x - 1; i <= x + 1; i++)
            if (j >= 0 && j < H && i >= 0 && i < W) n += mine[j][i];
    return n;
}

static void fill(unsigned long c, int x, int y, int w, int h) {
    XSetForeground(dpy, gc, c);
    XFillRectangle(dpy, win, gc, x, y, w, h);
}

static void bevel(int x, int y, int w, int h, int pressed) {
    fill(pressed ? dark : light, x, y, w, h);
    fill(pressed ? light : dark, x + 2, y + 2, w - 2, h - 2);
    fill(grey, x + 2, y + 2, w - 4, h - 4);
}

static void text(unsigned long c, int cx, int cy, const char *s) {
    int n = strlen(s);
    XSetForeground(dpy, gc, c);
    XDrawString(dpy, win, gc, cx - XTextWidth(font, s, n) / 2,
                cy + (font->ascent - font->descent) / 2, s, n);
}

static void draw_cell(int y, int x) {
    int px = left + x * CELL, py = TOP + y * CELL, mid = CELL / 2;
    int show = open_[y][x] || (state == 2 && mine[y][x] && !flag[y][x]);
    if (!show) {
        bevel(px, py, CELL, CELL, 0);
        if (flag[y][x]) {
            fill(black, px + 11, py + 6, 2, 12);
            fill(red, px + 5, py + 6, 7, 6);
        }
        return;
    }
    fill(dark, px, py, CELL, CELL);
    fill(open_[y][x] && mine[y][x] ? red : grey, px + 1, py + 1, CELL - 1, CELL - 1);
    if (mine[y][x]) {
        XSetForeground(dpy, gc, black);
        XFillArc(dpy, win, gc, px + 6, py + 6, 13, 13, 0, 360 * 64);
    } else {
        int n = around(y, x);
        char s[2] = {'0' + n, 0};
        if (n) text(numbers[n], px + mid, py + mid, s);
    }
}

static int level_x(int i) {
    return WIDTH / 2 - LEVEL_W / 2 + (i - 1) * LEVEL_STEP;
}

static void draw_top(void) {
    char s[64];
    int mid = TOP - 22;
    int t = state == 0 ? 0 : (state == 1 ? time(0) : ended) - started;
    fill(grey, 0, 0, WIDTH, TOP);
    for (int i = 0; i < 3; i++) {
        bevel(level_x(i), LEVEL_Y, LEVEL_W, LEVEL_H, i == level);
        text(black, level_x(i) + LEVEL_W / 2, LEVEL_Y + LEVEL_H / 2, levels[i].name);
    }
    snprintf(s, sizeof s, "Mines %d", MINES - flags);
    text(black, 44, mid, s);
    snprintf(s, sizeof s, "Time %d", t);
    text(black, WIDTH - 44, mid, s);
    bevel(WIDTH / 2 - 45, mid - 15, 90, 30, 0);
    text(black, WIDTH / 2, mid, state == 2 ? "Try again" : state == 3 ? "You won!" : "New game");
}

static void draw(void) {
    fill(grey, 0, 0, WIDTH, HEIGHT);
    draw_top();
    for (int y = 0; y < H; y++)
        for (int x = 0; x < W; x++) draw_cell(y, x);
}

static void reset(void) {
    memset(mine, 0, sizeof mine);
    memset(open_, 0, sizeof open_);
    memset(flag, 0, sizeof flag);
    state = opened = flags = 0;
}

static void set_level(int n) {
    level = n;
    W = levels[n].w, H = levels[n].h, MINES = levels[n].mines;
    WIDTH = W * CELL + PAD * 2;
    if (WIDTH < MIN_WIDTH) WIDTH = MIN_WIDTH;
    HEIGHT = H * CELL + TOP + PAD;
    left = (WIDTH - W * CELL) / 2;
    reset();
}

/* Fixes the window at the size of the current level. */
static void fit_window(void) {
    XSizeHints hints = {.flags = PMinSize | PMaxSize, .min_width = WIDTH, .max_width = WIDTH,
                        .min_height = HEIGHT, .max_height = HEIGHT};
    XSetWMNormalHints(dpy, win, &hints);
    XResizeWindow(dpy, win, WIDTH, HEIGHT);
}

static void reveal(int y, int x) {
    if (y < 0 || y >= H || x < 0 || x >= W || open_[y][x] || flag[y][x]) return;
    open_[y][x] = 1;
    if (mine[y][x]) {
        state = 2;
        return;
    }
    opened++;
    draw_cell(y, x);
    if (around(y, x) == 0)
        for (int j = -1; j <= 1; j++)
            for (int i = -1; i <= 1; i++) reveal(y + j, x + i);
}

static void click(int px, int py, int button) {
    if (py < TOP) {
        if (button != 1) return;
        if (py >= TOP - 37 && py < TOP - 7 && abs(px - WIDTH / 2) < 45) reset(), draw();
        for (int i = 0; i < 3; i++)
            if (py >= LEVEL_Y && py < LEVEL_Y + LEVEL_H && px >= level_x(i) && px < level_x(i) + LEVEL_W) {
                set_level(i);
                fit_window();
                draw();
                return;
            }
        return;
    }
    int x = (px - left) / CELL, y = (py - TOP) / CELL;
    if (px < left || x >= W || y >= H || state > 1) return;
    if (button == 3) {
        if (open_[y][x]) return;
        flag[y][x] ^= 1;
        flags += flag[y][x] ? 1 : -1;
        draw_cell(y, x);
        draw_top();
        return;
    }
    if (button != 1) return;
    if (state == 0) {
        for (int n = 0; n < MINES;) {
            int j = rand() % H, i = rand() % W;
            if (mine[j][i] || (abs(j - y) < 2 && abs(i - x) < 2)) continue;
            mine[j][i] = 1;
            n++;
        }
        started = time(0);
        state = 1;
    }
    reveal(y, x);
    if (state == 1 && opened == W * H - MINES) state = 3;
    if (state > 1) {
        ended = time(0);
        draw();
    }
}

int main(void) {
    static const char *names[9] = {"black", "blue", "dark green", "red", "navy",
                                   "maroon", "dark cyan", "black", "gray40"};
    srand(time(0));
    if (!(dpy = XOpenDisplay(0))) return fprintf(stderr, "mines: no display\n"), 1;
    grey = color("gray75"), light = color("white"), dark = color("gray50");
    white = light, black = color("black"), red = color("red");
    for (int i = 0; i < 9; i++) numbers[i] = color(names[i]);
    set_level(1);
    win = XCreateSimpleWindow(dpy, DefaultRootWindow(dpy), 0, 0, WIDTH, HEIGHT, 0, black, grey);
    XStoreName(dpy, win, "Minesweeper");
    XClassHint class = {"mines", "Mines"};
    XSetClassHint(dpy, win, &class);
    fit_window();
    Atom gone = XInternAtom(dpy, "WM_DELETE_WINDOW", 0);
    XSetWMProtocols(dpy, win, &gone, 1);
    XSelectInput(dpy, win, ExposureMask | ButtonPressMask);
    gc = XCreateGC(dpy, win, 0, 0);
    font = XLoadQueryFont(dpy, "-*-terminus-bold-*-*-*-16-*-*-*-*-*-iso10646-1");
    if (!font) font = XLoadQueryFont(dpy, "fixed");
    if (!font) return fprintf(stderr, "mines: no font\n"), 1;
    XSetFont(dpy, gc, font->fid);
    XMapWindow(dpy, win);
    for (;;) {
        /* Tick once a second while a game is running. */
        while (!XPending(dpy)) {
            struct timespec wait = {0, 30 * 1000 * 1000};
            static time_t last;
            nanosleep(&wait, 0);
            if (state == 1 && time(0) != last) last = time(0), draw_top(), XFlush(dpy);
        }
        XEvent e;
        XNextEvent(dpy, &e);
        if (e.type == Expose && e.xexpose.count == 0) draw();
        if (e.type == ButtonPress) click(e.xbutton.x, e.xbutton.y, e.xbutton.button);
        if (e.type == ClientMessage && (Atom)e.xclient.data.l[0] == gone) return 0;
    }
}
