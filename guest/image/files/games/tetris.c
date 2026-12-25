/* Tetris, with the usual modern rules: hold, a landing preview, pieces dealt
 * in shuffled sevens, and rotation that nudges off walls.
 *
 * Keys: left, right, down; up or X to rotate, Z to rotate back; space to drop;
 * C or Shift to hold; P to pause. By touch: tap to rotate, drag to move, flick
 * down to drop. */
#include "kit.h"

enum { W = 10, H = 20, HIDDEN = 2, CELL = 22, PAD = 10, SIDE = 126 };
enum { FIRST_REPEAT_MS = 170, REPEAT_MS = 45, LOCK_MS = 450 };

/* I O T S Z J L: four cells each, inside a box of the given size. */
static const struct { int box; signed char x[4], y[4]; unsigned long colour; } kinds[7] = {
    {4, {0, 1, 2, 3}, {1, 1, 1, 1}, 0xff8700}, {2, {0, 1, 0, 1}, {0, 0, 1, 1}, 0xe8d000},
    {3, {1, 0, 1, 2}, {0, 1, 1, 1}, 0xb040d0}, {3, {1, 2, 0, 1}, {0, 0, 1, 1}, 0x30c030},
    {3, {0, 1, 1, 2}, {0, 0, 1, 1}, 0xe03030}, {3, {0, 0, 1, 2}, {0, 1, 1, 1}, 0x3060e0},
    {3, {2, 0, 1, 2}, {0, 1, 1, 1}, 0x20c0d0},
};
struct piece { int kind, turn, x, y; };

static char board[H + HIDDEN][W]; /* 0 or a kind + 1 */
static struct piece piece;
static int bag[14], dealt, hold, held_once;
static int state, score, lines, best, record; /* state: 0 playing, 1 paused, 2 over */
static long long fall_at, lock_at, repeat_at;
static int going, soft, touch, touch_x, touch_y, touch_moved; /* going: -1 left, 1 right */
static long long touch_time;

static void cells(struct piece p, int x[4], int y[4]) {
    int last = kinds[p.kind].box - 1;
    for (int i = 0; i < 4; i++) {
        int a = kinds[p.kind].x[i], b = kinds[p.kind].y[i];
        for (int t = 0; t < p.turn; t++) {
            int old = a;
            a = last - b, b = old;
        }
        x[i] = p.x + a, y[i] = p.y + b;
    }
}

static int fits(struct piece p) {
    int x[4], y[4];
    cells(p, x, y);
    for (int i = 0; i < 4; i++)
        if (x[i] < 0 || x[i] >= W || y[i] < 0 || y[i] >= H + HIDDEN || board[y[i]][x[i]]) return 0;
    return 1;
}

static int level(void) { return lines / 10 + 1; }

static int fall_ms(void) {
    static const int ms[] = {800, 700, 600, 500, 410, 330, 260, 200, 150, 110, 90, 75, 60, 50, 40};
    int n = level() - 1, wait = ms[n < 14 ? n : 14];
    return soft && wait > 45 ? 45 : wait;
}

static void shuffle(int *at) {
    for (int i = 0; i < 7; i++) at[i] = i;
    for (int i = 6; i > 0; i--) {
        int j = rand() % (i + 1), t = at[i];
        at[i] = at[j], at[j] = t;
    }
}

static void keep_best(void) {
    if (score > best) best = score, record = 1, save_score("tetris", best);
}

static void enter(int kind) {
    piece = (struct piece){kind, 0, (W - kinds[kind].box) / 2, kind == 0 ? 0 : HIDDEN - 2};
    lock_at = 0;
    fall_at = now_ms() + fall_ms();
    if (!fits(piece)) {
        state = 2;
        keep_best();
    }
}

static void next(void) {
    int kind = bag[0];
    memmove(bag, bag + 1, 13 * sizeof *bag);
    if (++dealt == 7) shuffle(bag + 7), dealt = 0;
    held_once = 0;
    enter(kind);
}

static void reset(void) {
    keep_best();
    memset(board, 0, sizeof board);
    shuffle(bag), shuffle(bag + 7);
    dealt = 0, hold = -1, state = score = lines = record = going = soft = 0;
    next();
    redraw();
}

static void land(void) {
    static const int points[] = {0, 100, 300, 500, 800};
    int x[4], y[4], full = 0;
    cells(piece, x, y);
    for (int i = 0; i < 4; i++) board[y[i]][x[i]] = piece.kind + 1;
    for (int row = H + HIDDEN - 1; row >= 0;) {
        if (memchr(board[row], 0, W)) {
            row--;
            continue;
        }
        memmove(board[1], board[0], row * W);
        memset(board[0], 0, W);
        full++;
    }
    score += points[full] * level();
    lines += full;
    next();
}

static int shift(int dx, int dy) {
    struct piece p = piece;
    p.x += dx, p.y += dy;
    if (!fits(p)) return 0;
    piece = p;
    if (lock_at) lock_at = 0;
    redraw();
    return 1;
}

static void rotate(int by) {
    static const int nudge[][2] = {{0, 0}, {-1, 0}, {1, 0}, {0, -1}, {-1, -1}, {1, -1}, {-2, 0}, {2, 0}, {0, 1}, {0, -2}};
    for (unsigned i = 0; i < sizeof nudge / sizeof *nudge; i++) {
        struct piece p = piece;
        p.turn = (p.turn + by) & 3, p.x += nudge[i][0], p.y += nudge[i][1];
        if (fits(p)) {
            piece = p, lock_at = 0;
            redraw();
            return;
        }
    }
}

static struct piece landing(void) {
    struct piece p = piece;
    while (fits(p)) p.y++;
    p.y--;
    return p;
}

static void drop(void) {
    int y = piece.y;
    piece = landing();
    score += (piece.y - y) * 2;
    land();
    redraw();
}

static void swap_hold(void) {
    if (held_once) return;
    int kind = hold;
    hold = piece.kind;
    if (kind < 0) next();
    else enter(kind);
    held_once = 1;
    redraw();
}

static void plan(void) {
    due = 0;
    if (state) return;
    due = lock_at ? lock_at : fall_at;
    if (going && repeat_at < due) due = repeat_at;
}

static void tick(void) {
    long long now = now_ms();
    if (state) return;
    if (going && now >= repeat_at) shift(going, 0), repeat_at = now + REPEAT_MS;
    struct piece below = piece;
    below.y++;
    if (fits(below)) {
        lock_at = 0;
        if (now >= fall_at) {
            shift(0, 1);
            if (soft) score++;
            fall_at = now + fall_ms();
        }
    } else if (!lock_at) {
        lock_at = now + LOCK_MS;
    } else if (now >= lock_at) {
        land();
        redraw();
    }
    plan();
}

static void toggle_pause(void) {
    if (state < 2) state ^= 1;
    fall_at = now_ms() + fall_ms(), lock_at = 0, going = soft = 0;
    redraw();
    plan();
}

static void key(KeySym k, int repeat) {
    if (repeat) return;
    if (state == 2) {
        if (k == XK_Return) reset(), plan();
        return;
    }
    if (k == XK_p || k == XK_Escape || (state == 1 && k == XK_Return)) return toggle_pause();
    if (state) return;
    switch (k) {
    case XK_Left: case XK_a: case XK_j: going = -1; break;
    case XK_Right: case XK_d: case XK_l: going = 1; break;
    case XK_Down: case XK_s: soft = 1, fall_at = now_ms(); break;
    case XK_Up: case XK_x: case XK_w: case XK_k: rotate(1); break;
    case XK_z: rotate(3); break;
    case XK_space: drop(); break;
    case XK_c: case XK_Shift_L: case XK_Shift_R: swap_hold(); break;
    default: return;
    }
    if (going && (k == XK_Left || k == XK_a || k == XK_j || k == XK_Right || k == XK_d || k == XK_l))
        shift(going, 0), repeat_at = now_ms() + FIRST_REPEAT_MS;
    plan();
}

static void key_up(KeySym k) {
    if ((k == XK_Left || k == XK_a || k == XK_j) && going < 0) going = 0;
    if ((k == XK_Right || k == XK_d || k == XK_l) && going > 0) going = 0;
    if (k == XK_Down || k == XK_s) soft = 0, fall_at = now_ms() + fall_ms();
    plan();
}

enum { SIDE_X = PAD * 2 + W * CELL, BUTTON_Y = PAD + H * CELL - 64 };

static void press(int x, int y, int b) {
    touch = 0;
    if (b != 1) return;
    if (inside(x, y, SIDE_X, BUTTON_Y, SIDE - PAD, 28)) return reset(), plan();
    if (inside(x, y, SIDE_X, BUTTON_Y + 36, SIDE - PAD, 28)) return toggle_pause();
    if (state == 2) return reset(), plan();
    if (state == 1) return toggle_pause();
    if (inside(x, y, SIDE_X, PAD, SIDE - PAD, 84)) return swap_hold(), plan();
    if (x < SIDE_X) touch = 1, touch_moved = 0, touch_x = x, touch_y = y, touch_time = now_ms();
}

static void motion(int x, int y) {
    if (!touch || state) return;
    while (abs(x - touch_x) >= CELL && abs(x - touch_x) > abs(y - touch_y) / 2) {
        int way = x > touch_x ? 1 : -1;
        shift(way, 0);
        touch_x += way * CELL, touch_moved = 1;
    }
    /* A slow drag down moves the piece with the finger; a flick drops it. */
    if (now_ms() - touch_time > 250)
        while (y - touch_y >= CELL) shift(0, 1), touch_y += CELL, touch_moved = 1;
    plan();
}

static void release(int x, int y) {
    if (!touch || state) return;
    touch = 0;
    if (!touch_moved && abs(x - touch_x) < 12 && abs(y - touch_y) < 12) rotate(1);
    else if (y - touch_y > CELL * 2 && now_ms() - touch_time <= 300) drop();
    plan();
}

static void block(int x, int y, int size, unsigned long c) {
    fill(c, x, y, size, size);
    fill(0xffffff, x, y, size - 1, 2);
    fill(0xffffff, x, y, 2, size - 1);
    fill(0x404040, x, y + size - 2, size, 2);
    fill(0x404040, x + size - 2, y, 2, size);
}

static void small(int kind, int cx, int cy) {
    int x[4], y[4], size = 16, box = kinds[kind].box;
    cells((struct piece){kind, 0, 0, 0}, x, y);
    int high = kind == 0 ? 3 : 2; /* the long piece is on its box's second row */
    for (int i = 0; i < 4; i++)
        block(cx - box * size / 2 + x[i] * size, cy - high * size / 2 + y[i] * size, size, kinds[kind].colour);
}

static void draw(void) {
    char s[32];
    fill(GREY, 0, 0, game.width, game.height);
    fill(DARK, PAD - 2, PAD - 2, W * CELL + 4, H * CELL + 4);
    fill(BLACK, PAD, PAD, W * CELL, H * CELL);
    for (int x = 1; x < W; x++) fill(0x202020, PAD + x * CELL, PAD, 1, H * CELL);
    for (int y = 1; y < H; y++) fill(0x202020, PAD, PAD + y * CELL, W * CELL, 1);
    if (state != 1) {
        for (int y = 0; y < H; y++)
            for (int x = 0; x < W; x++) {
                int v = board[y + HIDDEN][x];
                if (v) block(PAD + x * CELL, PAD + y * CELL, CELL, kinds[v - 1].colour);
            }
        int x[4], y[4];
        cells(landing(), x, y);
        for (int i = 0; i < 4 && !state; i++)
            if (y[i] >= HIDDEN) {
                int px = PAD + x[i] * CELL, py = PAD + (y[i] - HIDDEN) * CELL;
                fill(kinds[piece.kind].colour, px + 1, py + 1, CELL - 2, CELL - 2);
                fill(0x181818, px + 3, py + 3, CELL - 6, CELL - 6);
            }
        cells(piece, x, y);
        for (int i = 0; i < 4; i++)
            if (y[i] >= HIDDEN) block(PAD + x[i] * CELL, PAD + (y[i] - HIDDEN) * CELL, CELL, kinds[piece.kind].colour);
    }
    int sx = SIDE_X, sw = SIDE - PAD, mid = sx + sw / 2;
    text_at(BLACK, 16, sx, PAD + 8, "Hold");
    fill(DARK, sx, PAD + 20, sw, 60), fill(BLACK, sx + 1, PAD + 21, sw - 2, 58);
    if (hold >= 0) small(hold, mid, PAD + 50);
    text_at(BLACK, 16, sx, PAD + 98, "Next");
    fill(DARK, sx, PAD + 110, sw, 140), fill(BLACK, sx + 1, PAD + 111, sw - 2, 138);
    for (int i = 0; i < 3; i++) small(bag[i], mid, PAD + 136 + i * 44);
    const char *names[] = {"Score", "Best", "Level", "Lines"};
    int values[] = {score, best > score ? best : score, level(), lines};
    for (int i = 0; i < 4; i++) {
        text_at(BLACK, 16, sx, PAD + 272 + i * 22, names[i]);
        snprintf(s, sizeof s, "%d", values[i]);
        text_at(BLACK, 16, sx + sw - strlen(s) * 8, PAD + 272 + i * 22, s);
    }
    button(sx, BUTTON_Y, sw, 28, "New game", 0);
    button(sx, BUTTON_Y + 36, sw, 28, state == 1 ? "Resume" : "Pause", 0);
    if (state == 1) banner(PAD + W * CELL / 2, PAD + H * CELL / 3, "Paused", "");
    if (state == 2) banner(PAD + W * CELL / 2, PAD + H * CELL / 3, record ? "New best!" : "Game over", "Tap or press Enter");
}

int main(void) {
    game.name = "tetris", game.title = "Tetris";
    game.width = SIDE_X + SIDE, game.height = PAD * 2 + H * CELL;
    game.draw = draw, game.press = press, game.motion = motion, game.release = release;
    game.key = key, game.key_up = key_up, game.tick = tick;
    open_window();
    best = load_score("tetris");
    atexit(keep_best);
    reset();
    plan();
    run();
}
