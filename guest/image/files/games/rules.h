/* The rules of chess. Squares run from a8 = 0 to h1 = 63. */
#include <ctype.h>
#include <stdlib.h>
#include <string.h>

struct position {
    char at[64]; /* 'P' for a white pawn, 'p' for a black one, 0 for empty */
    char castle[4]; /* K, Q, k, q */
    signed char passed; /* the square a pawn just skipped, or -1 */
    char black; /* to move */
    short quiet; /* half-moves since a capture or pawn move */
};
struct move { signed char from, to, promote; };

static int is_black(char c) { return c >= 'a'; }

static void set_up(struct position *p) {
    memset(p, 0, sizeof *p);
    memcpy(p->at, "rnbqkbnrpppppppp", 16);
    memcpy(p->at + 48, "PPPPPPPPRNBQKBNR", 16);
    memset(p->castle, 1, 4);
    p->passed = -1;
}

static int attacked(const struct position *p, int square, int by_black) {
    int x = square % 8, y = square / 8;
#define PIECE(px, py) ((px) < 0 || (py) < 0 || (px) > 7 || (py) > 7 ? 0 : p->at[(py) * 8 + (px)])
#define IS(c, kind) ((c) == (by_black ? tolower(kind) : (kind)))
    int back = by_black ? -1 : 1;
    if (IS(PIECE(x - 1, y + back), 'P') || IS(PIECE(x + 1, y + back), 'P')) return 1;
    for (int i = -2; i <= 2; i++)
        for (int j = -2; j <= 2; j++) {
            if (i * i + j * j == 5 && IS(PIECE(x + i, y + j), 'N')) return 1;
            if ((i || j) && abs(i) < 2 && abs(j) < 2) {
                if (IS(PIECE(x + i, y + j), 'K')) return 1;
                for (int n = 1; n < 8; n++) {
                    int c = PIECE(x + i * n, y + j * n);
                    if (!c && x + i * n >= 0 && x + i * n < 8 && y + j * n >= 0 && y + j * n < 8) continue;
                    if (c && (IS(c, 'Q') || IS(c, i && j ? 'B' : 'R'))) return 1;
                    break;
                }
            }
        }
    return 0;
#undef PIECE
#undef IS
}

static int in_check(const struct position *p, int black) {
    const char *king = memchr(p->at, black ? 'k' : 'K', 64);
    return king && attacked(p, king - p->at, !black);
}

static void apply(struct position *p, struct move m) {
    char piece = p->at[(int)m.from], kind = toupper(piece);
    int x = m.to % 8, passed = p->passed;
    p->quiet = kind == 'P' || p->at[(int)m.to] ? 0 : p->quiet + 1;
    p->passed = -1;
    if (kind == 'P' && m.to == passed) p->at[m.to + (p->black ? -8 : 8)] = 0;
    if (kind == 'P' && abs(m.to - m.from) == 16) p->passed = (m.to + m.from) / 2;
    if (kind == 'K' && abs(m.to - m.from) == 2) {
        int rook = x == 6 ? m.to + 1 : m.to - 2, beside = x == 6 ? m.to - 1 : m.to + 1;
        p->at[beside] = p->at[rook], p->at[rook] = 0;
    }
    if (kind == 'K') p->castle[p->black * 2] = p->castle[p->black * 2 + 1] = 0;
    static const int corners[4] = {63, 56, 7, 0};
    for (int i = 0; i < 4; i++)
        if (m.from == corners[i] || m.to == corners[i]) p->castle[i] = 0;
    p->at[(int)m.to] = m.promote ? (p->black ? tolower(m.promote) : m.promote) : piece;
    p->at[(int)m.from] = 0;
    p->black = !p->black;
}

static int add(const struct position *p, struct move *list, int n, int from, int to) {
    char kind = toupper(p->at[from]);
    int last = kind == 'P' && (to < 8 || to > 55);
    struct position next = *p;
    apply(&next, (struct move){from, to, last ? 'Q' : 0});
    if (in_check(&next, p->black)) return n;
    for (int i = 0; i < (last ? 4 : 1); i++) list[n++] = (struct move){from, to, last ? "QRBN"[i] : 0};
    return n;
}

/* Fills the list with every legal move, at most 218, and returns how many. */
static int legal_moves(const struct position *p, struct move *list) {
    int n = 0;
    for (int from = 0; from < 64; from++) {
        char c = p->at[from], kind = toupper(c);
        int x = from % 8, y = from / 8;
        if (!c || is_black(c) != p->black) continue;
        if (kind == 'P') {
            int ahead = p->black ? 8 : -8;
            if (!p->at[from + ahead]) {
                n = add(p, list, n, from, from + ahead);
                if (y == (p->black ? 1 : 6) && !p->at[from + ahead * 2]) n = add(p, list, n, from, from + ahead * 2);
            }
            for (int side = -1; side <= 1; side += 2) {
                int to = from + ahead + side;
                if (x + side < 0 || x + side > 7) continue;
                if (to == p->passed || (p->at[to] && is_black(p->at[to]) != p->black)) n = add(p, list, n, from, to);
            }
            continue;
        }
        for (int i = -2; i <= 2; i++)
            for (int j = -2; j <= 2; j++) {
                int knight = i * i + j * j == 5, near = (i || j) && abs(i) < 2 && abs(j) < 2;
                if (kind == 'N' ? !knight : !near) continue;
                if ((kind == 'B' && !(i && j)) || (kind == 'R' && i && j)) continue;
                for (int k = 1; k < (kind == 'N' || kind == 'K' ? 2 : 8); k++) {
                    int tx = x + i * k, ty = y + j * k;
                    if (tx < 0 || ty < 0 || tx > 7 || ty > 7) break;
                    char there = p->at[ty * 8 + tx];
                    if (there && is_black(there) == p->black) break;
                    n = add(p, list, n, from, ty * 8 + tx);
                    if (there) break;
                }
            }
        if (kind == 'K' && !in_check(p, p->black)) {
            if (p->castle[p->black * 2] && !p->at[from + 1] && !p->at[from + 2] && !attacked(p, from + 1, !p->black))
                n = add(p, list, n, from, from + 2);
            if (p->castle[p->black * 2 + 1] && !p->at[from - 1] && !p->at[from - 2] && !p->at[from - 3] &&
                !attacked(p, from - 1, !p->black))
                n = add(p, list, n, from, from - 2);
        }
    }
    return n;
}
