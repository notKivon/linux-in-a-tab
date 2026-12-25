/* Snake. Arrow keys or WASD to turn, or swipe. */
#include "kit.h"

enum { W = 20, H = 18, CELL = 20, TOP = 40, PAD = 8 };

static struct { signed char x, y; } body[W * H], food; /* body[0] is the head */
static int length, dx, dy, queue[2], queued;
static int state, score, best, record; /* state: 0 ready, 1 playing, 2 paused, 3 over */

static int hits(int x, int y, int n) {
    for (int i = 0; i < n; i++)
        if (body[i].x == x && body[i].y == y) return 1;
    return 0;
}

static void place_food(void) {
    do food.x = rand() % W, food.y = rand() % H;
    while (hits(food.x, food.y, length));
}

static void keep_best(void) {
    if (score > best) best = score, record = 1, save_score("snake", best);
}

static void reset(void) {
    keep_best();
    length = 4, dx = 1, dy = 0, queued = 0, score = 0, state = 0, record = 0, due = 0;
    for (int i = 0; i < length; i++) body[i].x = W / 2 - i, body[i].y = H / 2;
    place_food();
    redraw();
}

static int pace(void) { return score > 45 ? 65 : 155 - score * 2; }

static void over(void) {
    state = 3;
    keep_best();
    redraw();
}

static void tick(void) {
    if (state != 1) return;
    if (queued) {
        KeySym k = queue[0];
        queue[0] = queue[1], queued--;
        dx = k == XK_Right ? 1 : k == XK_Left ? -1 : 0;
        dy = k == XK_Down ? 1 : k == XK_Up ? -1 : 0;
    }
    int x = body[0].x + dx, y = body[0].y + dy;
    int eats = x == food.x && y == food.y;
    /* The tail moves out of the way, unless the snake is growing. */
    if (x < 0 || y < 0 || x >= W || y >= H || hits(x, y, length - !eats)) return over();
    if (eats) length++, score++;
    memmove(body + 1, body, (length - 1) * sizeof *body);
    body[0].x = x, body[0].y = y;
    if (length == W * H) return over();
    if (eats) place_food();
    due = now_ms() + pace();
    redraw();
}

static void turn(KeySym k) {
    if (state == 3) return;
    int across = queued ? queue[queued - 1] == XK_Left || queue[queued - 1] == XK_Right : dx != 0;
    int wants_across = k == XK_Left || k == XK_Right;
    if (state != 1) {
        state = 1, due = now_ms() + pace();
        redraw();
    }
    if (across != wants_across && queued < 2) queue[queued++] = k;
}

static void key(KeySym k, int repeat) {
    if (repeat) return;
    if (k == XK_w) k = XK_Up;
    if (k == XK_a) k = XK_Left;
    if (k == XK_s) k = XK_Down;
    if (k == XK_d) k = XK_Right;
    if (k == XK_Up || k == XK_Down || k == XK_Left || k == XK_Right) {
        turn(k);
    } else if (k == XK_Return || k == XK_space || k == XK_p) {
        if (state == 3) reset();
        else if (state == 1) state = 2, due = 0;
        else state = 1, due = now_ms() + pace();
        redraw();
    }
}

static void press(int x, int y, int b) {
    swipe_from(x, y);
    if (b == 1 && (state == 3 || inside(x, y, game.width / 2 - 45, 6, 90, 28))) reset();
}

static void motion(int x, int y) {
    KeySym k = swipe(x, y, 24);
    if (k) turn(k);
}

static void draw(void) {
    char s[32];
    fill(GREY, 0, 0, game.width, game.height);
    snprintf(s, sizeof s, "Score %d", score);
    text_at(BLACK, 16, PAD + 4, TOP / 2, s);
    snprintf(s, sizeof s, "Best %d", best);
    text_at(BLACK, 16, game.width - PAD - 4 - strlen(s) * 8, TOP / 2, s);
    button(game.width / 2 - 45, 6, 90, 28, "New game", 0);
    fill(DARK, PAD - 2, TOP - 2, W * CELL + 4, H * CELL + 4);
    fill(0x103010, PAD, TOP, W * CELL, H * CELL);
    for (int i = length - 1; i >= 0; i--) {
        int x = PAD + body[i].x * CELL, y = TOP + body[i].y * CELL;
        fill(i ? 0x40c040 : 0xa0f060, x + 1, y + 1, CELL - 2, CELL - 2);
    }
    int hx = PAD + body[0].x * CELL + 8, hy = TOP + body[0].y * CELL + 8;
    fill(BLACK, hx + dx * 4 + dy * 4, hy + dy * 4 + dx * 4, 4, 4);
    fill(BLACK, hx + dx * 4 - dy * 4, hy + dy * 4 - dx * 4, 4, 4);
    XSetForeground(dpy, gc, 0xff4040);
    XFillArc(dpy, page, gc, PAD + food.x * CELL + 2, TOP + food.y * CELL + 2, CELL - 4, CELL - 4, 0, 360 * 64);
    int cx = game.width / 2, cy = TOP + H * CELL / 4;
    if (state == 0) banner(cx, cy, "Swipe or use arrows", "");
    if (state == 2) banner(cx, cy, "Paused", "");
    if (state == 3) banner(cx, cy, length == W * H ? "You won!" : record ? "New best!" : "Game over", "Tap or press Enter");
}

int main(void) {
    game.name = "snake", game.title = "Snake";
    game.width = W * CELL + PAD * 2, game.height = TOP + H * CELL + PAD;
    game.draw = draw, game.press = press, game.motion = motion, game.key = key, game.tick = tick;
    open_window();
    best = load_score("snake");
    atexit(keep_best);
    reset();
    run();
}
