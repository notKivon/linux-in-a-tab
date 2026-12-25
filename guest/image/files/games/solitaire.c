/* Klondike solitaire. Drag cards, or tap one to send it where it fits. */
#include "kit.h"

enum { CW = 66, CH = 92, GAP = 9, PAD = 10, TOP = 46, TABLE_Y = TOP + CH + 14, WIDTH = PAD * 2 + CW * 7 + GAP * 6, HEIGHT = 590 };
enum { STOCK, WASTE, FOUNDATION, TABLE = FOUNDATION + 4, PILES = TABLE + 7, UNDOS = 400 };

struct table {
    signed char card[PILES][52]; /* 0 to 51: suit * 13 + rank */
    signed char count[PILES], down[PILES]; /* down: how many are face down */
    int moves;
} t;
static struct table undos[UNDOS];
static int undo_at, undo_count;
static int three; /* deals three cards at a time */
static int from = -1, grabbed, grab_x, grab_y, mouse_x, mouse_y, dragging; /* from: the pile being dragged */
static int won, finishing, wins;
static int next_deal;

static int suit(int c) { return c / 13; }
static int rank_(int c) { return c % 13; }
static int is_red(int c) { return suit(c) == 1 || suit(c) == 2; }

static void remember(void) {
    undos[undo_at] = t;
    undo_at = (undo_at + 1) % UNDOS;
    if (undo_count < UNDOS) undo_count++;
}

static void deal(void) {
    int deck[52], n = 0;
    three = next_deal;
    for (int i = 0; i < 52; i++) deck[i] = i;
    for (int i = 51; i > 0; i--) {
        int j = rand() % (i + 1), c = deck[i];
        deck[i] = deck[j], deck[j] = c;
    }
    memset(&t, 0, sizeof t);
    for (int p = 0; p < 7; p++) {
        for (int i = 0; i <= p; i++) t.card[TABLE + p][i] = deck[n++];
        t.count[TABLE + p] = p + 1, t.down[TABLE + p] = p;
    }
    while (n < 52) t.card[STOCK][t.count[STOCK]++] = deck[n++];
    undo_count = won = finishing = 0, from = -1, due = 0;
    redraw();
}

/* Where card i of a pile is. Long columns close up to fit the window. */
static int step(int p) {
    int up = t.count[p] - t.down[p] - 1, room = HEIGHT - 8 - TABLE_Y - CH - t.down[p] * 8;
    return up > 0 && up * 24 > room ? room / up : 24;
}

static void place(int p, int i, int *x, int *y) {
    if (p >= TABLE) {
        *x = PAD + (p - TABLE) * (CW + GAP);
        *y = TABLE_Y + (i < t.down[p] ? i * 8 : t.down[p] * 8 + (i - t.down[p]) * step(p));
        return;
    }
    int column = p == STOCK ? 0 : p == WASTE ? 1 : p - FOUNDATION + 3;
    *x = PAD + column * (CW + GAP), *y = TOP;
    if (p == WASTE && three) {
        int shown = t.count[p] < 3 ? t.count[p] : 3, at = i - (t.count[p] - shown);
        *x += at > 0 ? at * 18 : 0;
    }
}

static int accepts(int p, int card, int n) {
    int count = t.count[p], top = count ? t.card[p][count - 1] : -1;
    if (p >= FOUNDATION && p < TABLE)
        return n == 1 && (count ? suit(top) == suit(card) && rank_(card) == rank_(top) + 1 : rank_(card) == 0);
    if (p >= TABLE) return count ? is_red(top) != is_red(card) && rank_(top) == rank_(card) + 1 : rank_(card) == 12;
    return 0;
}

static void check_end(void) {
    int home = 0, hidden = t.count[STOCK] + t.count[WASTE];
    for (int p = FOUNDATION; p < TABLE; p++) home += t.count[p];
    for (int p = TABLE; p < PILES; p++) hidden += t.down[p];
    if (home == 52) {
        if (!won) save_score("solitaire", ++wins);
        won = 1, finishing = 0, due = 0;
    } else if (!hidden && !finishing) {
        finishing = 1, due = now_ms() + 150; /* Nothing left to decide. */
    }
}

static void move(int a, int i, int b) {
    int n = t.count[a] - i;
    memcpy(t.card[b] + t.count[b], t.card[a] + i, n);
    t.count[b] += n, t.count[a] = i;
    if (a >= TABLE && i && t.down[a] == i) t.down[a]--;
    t.moves++;
    check_end();
    redraw();
}

static void draw_stock(void) {
    if (!t.count[STOCK] && !t.count[WASTE]) return;
    remember();
    if (t.count[STOCK]) {
        for (int i = 0; i < (three ? 3 : 1) && t.count[STOCK]; i++)
            t.card[WASTE][t.count[WASTE]++] = t.card[STOCK][--t.count[STOCK]];
    } else {
        while (t.count[WASTE]) t.card[STOCK][t.count[STOCK]++] = t.card[WASTE][--t.count[WASTE]];
    }
    t.moves++;
    redraw();
}

/* Sends a card home if it fits there, or else to the first column it fits. */
static int send(int p, int i) {
    int card = t.card[p][i], n = t.count[p] - i;
    for (int b = FOUNDATION; b < PILES; b++) {
        if (b == p || !accepts(b, card, n)) continue;
        if (b >= TABLE && !t.count[b] && i == 0 && p >= TABLE) continue; /* a king already in place */
        if (p >= FOUNDATION && p < TABLE && b < TABLE) continue;
        remember();
        move(p, i, b);
        return 1;
    }
    return 0;
}

static void tick(void) {
    if (!finishing) return;
    for (int p = TABLE; p < PILES; p++) {
        if (!t.count[p]) continue;
        int card = t.card[p][t.count[p] - 1];
        for (int b = FOUNDATION; b < TABLE; b++)
            if (accepts(b, card, 1)) {
                due = now_ms() + 90;
                move(p, t.count[p] - 1, b);
                return;
            }
    }
    finishing = 0;
}

static int find(int x, int y, int *index) {
    for (int p = 0; p < PILES; p++) {
        int px, py;
        for (int i = t.count[p] - 1; i >= 0; i--) {
            place(p, i, &px, &py);
            if (inside(x, y, px, py, CW, CH)) return *index = i, p;
            if (p < TABLE) break;
        }
        if (!t.count[p]) {
            place(p, 0, &px, &py);
            if (inside(x, y, px, py, CW, CH)) return *index = -1, p;
        }
    }
    return -1;
}

static void undo(void) {
    if (!undo_count || won || finishing) return;
    undo_at = (undo_at + UNDOS - 1) % UNDOS, undo_count--;
    int moves = t.moves;
    t = undos[undo_at];
    t.moves = moves + 1;
    redraw();
}

static void press(int x, int y, int b) {
    int i;
    if (b != 1) return;
    if (inside(x, y, PAD, 5, 90, 30) || won) return deal();
    if (inside(x, y, PAD + 98, 8, 64, 30)) return undo();
    if (inside(x, y, PAD + 170, 5, 112, 30)) {
        next_deal = !next_deal;
        return deal();
    }
    if (finishing) return;
    int p = find(x, y, &i);
    if (p == STOCK) return draw_stock();
    if (p < 0 || i < t.down[p]) return;
    int px, py;
    place(p, i, &px, &py);
    from = p, grabbed = i, grab_x = x - px, grab_y = y - py, mouse_x = x, mouse_y = y, dragging = 0;
}

static void motion(int x, int y) {
    if (from < 0) return;
    if (!dragging && abs(x - mouse_x) < 6 && abs(y - mouse_y) < 6) return;
    dragging = 1, mouse_x = x, mouse_y = y;
    redraw();
}

static void release(int x, int y) {
    if (from < 0) return;
    int p = from, card = t.card[p][grabbed], n = t.count[p] - grabbed, target = -1, most = 0;
    from = -1;
    redraw();
    if (!dragging) {
        if (p < FOUNDATION || p >= TABLE) send(p, grabbed);
        return;
    }
    /* The pile that the dragged card covers most of. */
    for (int b = FOUNDATION; b < PILES; b++) {
        int px, py;
        if (b == p || !accepts(b, card, n)) continue;
        place(b, t.count[b] ? t.count[b] - 1 : 0, &px, &py);
        int w = CW - abs(x - grab_x - px), h = CH - abs(y - grab_y - py);
        if (b >= TABLE && y - grab_y > py) h = CH;
        if (w > 0 && h > 0 && w * h > most) most = w * h, target = b;
    }
    if (target < 0) return;
    remember();
    move(p, grabbed, target);
}

static void key(KeySym k, int repeat) {
    if (repeat || from >= 0) return; /* A card is being held. */
    if (k == XK_u || k == XK_z || k == XK_BackSpace) undo();
    if (k == XK_space && !won && !finishing) draw_stock();
    if (k == XK_n || (k == XK_Return && won)) deal();
}

static void suit_at(int s, int size, int cx, int cy) {
    static const XChar2b suits[] = {{0x26, 0x60}, {0x26, 0x65}, {0x26, 0x66}, {0x26, 0x63}};
    XFontStruct *f = font(size);
    XSetFont(dpy, gc, f->fid);
    XDrawString16(dpy, page, gc, cx - XTextWidth16(f, &suits[s], 1) / 2, cy + (f->ascent - f->descent) / 2, &suits[s], 1);
}

static void outline(int x, int y, unsigned long c) {
    XSetForeground(dpy, gc, c);
    XDrawRectangle(dpy, page, gc, x, y, CW - 1, CH - 1);
}

static void draw_card(int x, int y, int card, int up) {
    static const char *ranks[] = {"A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K"};
    fill(BLACK, x, y, CW, CH);
    fill(WHITE, x + 1, y + 1, CW - 2, CH - 2);
    if (!up) {
        fill(NAVY, x + 4, y + 4, CW - 8, CH - 8);
        XSetForeground(dpy, gc, 0x4060c0);
        for (int i = 8; i < CW - 8; i += 6) XDrawLine(dpy, page, gc, x + i, y + 6, x + i, y + CH - 7);
        for (int i = 8; i < CH - 8; i += 6) XDrawLine(dpy, page, gc, x + 6, y + i, x + CW - 7, y + i);
        return;
    }
    unsigned long c = is_red(card) ? 0xd00000 : BLACK;
    const char *r = ranks[rank_(card)];
    text_at(c, 20, x + 5, y + 13, r);
    suit_at(suit(card), 20, x + CW - 13, y + 13);
    if (rank_(card) > 9) {
        fill(is_red(card) ? 0xffe0d0 : 0xd8e0f0, x + 14, y + 27, CW - 28, CH - 36);
        text(c, 32, x + CW / 2, y + 46, r);
        suit_at(suit(card), 28, x + CW / 2, y + 71);
    } else {
        suit_at(suit(card), 32, x + CW / 2, y + CH / 2 + 12);
    }
}

static void draw(void) {
    char s[48];
    fill(0x008000, 0, 0, WIDTH, HEIGHT);
    fill(GREY, 0, 0, WIDTH, 40);
    button(PAD, 5, 90, 30, "New game", 0);
    button(PAD + 98, 5, 64, 30, "Undo", 0);
    button(PAD + 170, 5, 112, 30, next_deal ? "Next deal: 3" : "Next deal: 1", 0);
    snprintf(s, sizeof s, "Moves %d  Wins %d", t.moves, wins);
    text_at(BLACK, 16, WIDTH - PAD - strlen(s) * 8, 20, s);
    for (int p = 0; p < PILES; p++) {
        int x, y, n = t.count[p] - (p == from && dragging ? t.count[p] - grabbed : 0);
        if (!n) {
            place(p, 0, &x, &y);
            if (p != WASTE) outline(x, y, 0x40a040);
            if (p == STOCK && t.count[WASTE]) text(0x80d080, 32, x + CW / 2, y + CH / 2, "O");
            if (p >= FOUNDATION && p < TABLE) text(0x40a040, 32, x + CW / 2, y + CH / 2, "A");
            continue;
        }
        int first = p >= TABLE ? 0 : p == WASTE && three && n > 3 ? n - 3 : p == WASTE && three ? 0 : n - 1;
        for (int i = first; i < n; i++) {
            place(p, i, &x, &y);
            draw_card(x, y, t.card[p][i], p != STOCK && i >= t.down[p]);
        }
    }
    if (from >= 0 && dragging)
        for (int i = grabbed; i < t.count[from]; i++)
            draw_card(mouse_x - grab_x, mouse_y - grab_y + (i - grabbed) * 24, t.card[from][i], 1);
    if (won) banner(WIDTH / 2, 320, "You won!", "Tap to restart");
}

#ifndef TEST
int main(void) {
    game.name = "solitaire", game.title = "Solitaire", game.width = WIDTH, game.height = HEIGHT;
    game.draw = draw, game.press = press, game.motion = motion, game.release = release;
    game.key = key, game.tick = tick;
    open_window();
    wins = load_score("solitaire");
    deal();
    run();
}
#endif
