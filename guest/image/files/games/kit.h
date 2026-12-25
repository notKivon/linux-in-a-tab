/* What the small games share: a window in the style of Windows 95, input from
 * mouse, touch and keyboard, and saved scores. Drawn with plain Xlib.
 *
 * A game fills in `game` and calls run(). It draws everything in draw(), which
 * runs after any event or tick that calls redraw(). */
#include <X11/XKBlib.h>
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/keysym.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>

#define UNUSED __attribute__((unused))

/* The screen always has 24-bit colour, so a colour is its own pixel value. */
enum { GREY = 0xc0c0c0, DARK = 0x808080, WHITE = 0xffffff, BLACK = 0, RED = 0xff0000, NAVY = 0x000080 };

static struct {
    const char *name, *title; /* the class, for the icon, and the title bar */
    int width, height;
    void (*draw)(void);
    void (*press)(int x, int y, int button);
    void (*motion)(int x, int y); /* only while the left button is down */
    void (*release)(int x, int y);
    void (*key)(KeySym key, int repeat);
    void (*key_up)(KeySym key);
    void (*tick)(void); /* runs when `due` passes */
} game;

static Display *dpy;
static Window win;
static Drawable page; /* drawn here first, so nothing flickers */
static GC gc;
static long long due; /* in milliseconds; 0 for never */
static int dirty, fd_watched = -1;
static void (*fd_ready)(void); /* runs when fd_watched has something to read */

static long long now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000LL + t.tv_nsec / 1000000;
}

static void redraw(void) { dirty = 1; }

/* Drawing */

static void fill(unsigned long c, int x, int y, int w, int h) {
    XSetForeground(dpy, gc, c);
    XFillRectangle(dpy, page, gc, x, y, w, h);
}

static void bevel(int x, int y, int w, int h, int pressed) {
    fill(pressed ? DARK : WHITE, x, y, w, h);
    fill(pressed ? WHITE : DARK, x + 2, y + 2, w - 2, h - 2);
    fill(GREY, x + 2, y + 2, w - 4, h - 4);
}

/* Terminus comes in sizes 12 to 32. */
static XFontStruct *font(int size) {
    static XFontStruct *loaded[40];
    if (!loaded[size]) {
        char name[80];
        snprintf(name, sizeof name, "-*-terminus-bold-*-*-*-%d-*-*-*-*-*-iso10646-1", size);
        loaded[size] = XLoadQueryFont(dpy, name);
        if (!loaded[size]) loaded[size] = XLoadQueryFont(dpy, "fixed");
        if (!loaded[size]) fprintf(stderr, "%s: no font\n", game.name), exit(1);
    }
    return loaded[size];
}

static void text_at(unsigned long c, int size, int x, int cy, const char *s) {
    XFontStruct *f = font(size);
    XSetForeground(dpy, gc, c);
    XSetFont(dpy, gc, f->fid);
    XDrawString(dpy, page, gc, x, cy + (f->ascent - f->descent) / 2, s, strlen(s));
}

static void text(unsigned long c, int size, int cx, int cy, const char *s) {
    text_at(c, size, cx - XTextWidth(font(size), s, strlen(s)) / 2, cy, s);
}

UNUSED static void button(int x, int y, int w, int h, const char *label, int pressed) {
    bevel(x, y, w, h, pressed);
    text(BLACK, 16, x + w / 2, y + h / 2, label);
}

UNUSED static int inside(int px, int py, int x, int y, int w, int h) {
    return px >= x && py >= y && px < x + w && py < y + h;
}

/* A line of text on a raised panel in the middle of an area. */
UNUSED static void banner(int cx, int cy, const char *first, const char *second) {
    int a = strlen(first), b = strlen(second), w = (a > b ? a : b) * 8 + 40;
    int h = b ? 64 : 42;
    bevel(cx - w / 2, cy - h / 2, w, h, 0);
    text(BLACK, 16, cx, cy - (b ? 11 : 0), first);
    if (b) text(BLACK, 16, cx, cy + 11, second);
}

/* Changes the size of the window, which the player can't. */
static void fit_window(int width, int height) {
    XSizeHints hints = {.flags = PMinSize | PMaxSize | USPosition, .min_width = width, .max_width = width,
                        .min_height = height, .max_height = height};
    XSetWMNormalHints(dpy, win, &hints);
    XResizeWindow(dpy, win, width, height);
    /* Open in the middle; later changes of size leave the window where it is. */
    if (!page) XMoveWindow(dpy, win, (DisplayWidth(dpy, 0) - width) / 2, (DisplayHeight(dpy, 0) - height - 48) / 2);
    if (page) XFreePixmap(dpy, page);
    page = XCreatePixmap(dpy, win, width, height, DefaultDepth(dpy, 0));
    game.width = width, game.height = height;
    redraw();
}

/* Scores */

static const char *score_file(const char *name) {
    static char path[256];
    const char *home = getenv("HOME");
    snprintf(path, sizeof path, "%s/.scores", home ? home : "/root");
    mkdir(path, 0755);
    snprintf(path + strlen(path), sizeof path - strlen(path), "/%s", name);
    return path;
}

UNUSED static int load_score(const char *name) {
    int score = 0;
    FILE *f = fopen(score_file(name), "r");
    if (f) {
        if (fscanf(f, "%d", &score) != 1) score = 0;
        fclose(f);
    }
    return score;
}

UNUSED static void save_score(const char *name, int score) {
    FILE *f = fopen(score_file(name), "w");
    if (f) fprintf(f, "%d\n", score), fclose(f);
}

/* Swipes: call swipe_from() on press and swipe() on motion, which returns the
 * arrow key for each `far` pixels the finger moves, or 0. */
static int swipe_x, swipe_y;

UNUSED static void swipe_from(int x, int y) { swipe_x = x, swipe_y = y; }

UNUSED static KeySym swipe(int x, int y, int far) {
    int dx = x - swipe_x, dy = y - swipe_y;
    if (abs(dx) < far && abs(dy) < far) return 0;
    swipe_from(x, y);
    if (abs(dx) > abs(dy)) return dx > 0 ? XK_Right : XK_Left;
    return dy > 0 ? XK_Down : XK_Up;
}

/* The main loop */

static void open_window(void) {
    srand(time(0) ^ now_ms());
    if (!(dpy = XOpenDisplay(0))) fprintf(stderr, "%s: no display\n", game.name), exit(1);
    win = XCreateSimpleWindow(dpy, DefaultRootWindow(dpy), 0, 0, game.width, game.height, 0, BLACK, GREY);
    XStoreName(dpy, win, game.title);
    char class[32];
    snprintf(class, sizeof class, "%s", game.name);
    class[0] -= class[0] >= 'a' && class[0] <= 'z' ? 32 : 0;
    XSetClassHint(dpy, win, &(XClassHint){(char *)game.name, class});
    XSelectInput(dpy, win, ExposureMask | ButtonPressMask | ButtonReleaseMask | Button1MotionMask |
                               KeyPressMask | KeyReleaseMask | FocusChangeMask);
    XkbSetDetectableAutoRepeat(dpy, 1, 0);
    gc = XCreateGC(dpy, win, 0, 0);
    XSetGraphicsExposures(dpy, gc, 0);
    fit_window(game.width, game.height);
}

static void handle(XEvent *e, Atom gone) {
    static char held[256];
    int code = e->xkey.keycode & 255;
    switch (e->type) {
    case Expose:
        if (e->xexpose.count == 0) redraw();
        break;
    case ButtonPress:
        if (game.press && e->xbutton.button <= 3) game.press(e->xbutton.x, e->xbutton.y, e->xbutton.button);
        break;
    case ButtonRelease:
        if (game.release && e->xbutton.button == 1) game.release(e->xbutton.x, e->xbutton.y);
        break;
    case MotionNotify:
        /* Only the latest position matters, up to the next click or key. */
        for (XEvent after; XPending(dpy) && (XPeekEvent(dpy, &after), after.type == MotionNotify);) XNextEvent(dpy, e);
        if (game.motion) game.motion(e->xmotion.x, e->xmotion.y);
        break;
    case KeyPress:
        if (game.key) game.key(XkbKeycodeToKeysym(dpy, code, 0, 0), held[code]);
        held[code] = 1;
        break;
    case KeyRelease:
        held[code] = 0;
        if (game.key_up) game.key_up(XkbKeycodeToKeysym(dpy, code, 0, 0));
        break;
    case FocusOut:
        /* Whatever is held will be let go somewhere else. */
        for (code = 0; code < 256; code++) {
            if (held[code] && game.key_up) game.key_up(XkbKeycodeToKeysym(dpy, code, 0, 0));
            held[code] = 0;
        }
        break;
    case ClientMessage:
        if ((Atom)e->xclient.data.l[0] == gone) XCloseDisplay(dpy), exit(0);
        break;
    }
}

static void run(void) {
    if (!dpy) open_window();
    Atom gone = XInternAtom(dpy, "WM_DELETE_WINDOW", 0);
    XSetWMProtocols(dpy, win, &gone, 1);
    XMapWindow(dpy, win);
    for (;;) {
        while (XPending(dpy)) {
            XEvent e;
            XNextEvent(dpy, &e);
            handle(&e, gone);
        }
        if (due && now_ms() >= due) {
            due = 0;
            game.tick();
        }
        if (dirty) {
            dirty = 0;
            game.draw();
            XCopyArea(dpy, page, win, gc, 0, 0, game.width, game.height, 0, 0);
        }
        if (XPending(dpy)) continue; /* This also sends what was drawn. */
        long long wait = due ? due - now_ms() : -1;
        struct pollfd fds[2] = {{ConnectionNumber(dpy), POLLIN, 0}, {fd_watched, POLLIN, 0}};
        poll(fds, 2, due && wait < 0 ? 0 : (int)wait);
        if (fds[1].revents && fd_ready) fd_ready();
    }
}
