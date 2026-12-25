/* Plays Game Boy games, using the Peanut-GB emulator. Lists the .gb files in
 * the Game Boy folder and the home folder.
 *
 * Keys: arrows; X for A, Z for B; Enter for Start; Shift for Select; Escape to
 * go back to the list. Saved games are kept beside each game, as .sav files. */
#include "kit.h"
#include <X11/extensions/XShm.h>
#include <dirent.h>
#include <fcntl.h>
#include <setjmp.h>
#include <stdint.h>
#include <sys/ioctl.h>
#include <sys/shm.h>
#include <sys/soundcard.h>
#include <unistd.h>

#include "minigb_apu.h"
static struct minigb_apu_ctx apu;
static uint8_t audio_read(uint16_t at) { return minigb_apu_audio_read(&apu, at); }
static void audio_write(uint16_t at, uint8_t v) { minigb_apu_audio_write(&apu, at, v); }
#define ENABLE_SOUND 1
#define PEANUT_GB_12_COLOUR 0
#include "peanut_gb.h"

enum { W = LCD_WIDTH, H = LCD_HEIGHT, SCALE = 2, ROW = 36, LIST_Y = 40, SHOWN = 6 };

static struct gb_s gb;
static uint8_t *rom, cart[0x20000];
static size_t rom_size;
static char save_path[600], games[64][512];
static Cursor no_cursor;
static int count, scroll, chosen, playing, unsaved, dsp = -1;
static char problem[64];
static long long frame, began, saved_at;
static uint32_t *pixels;
static XImage *image;
static XShmSegmentInfo shared;

static uint8_t read_rom(struct gb_s *g, const uint_fast32_t at) { return at < rom_size ? rom[at] : 0xff; }
static uint8_t read_cart(struct gb_s *g, const uint_fast32_t at) { return at < sizeof cart ? cart[at] : 0xff; }
static void write_cart(struct gb_s *g, const uint_fast32_t at, const uint8_t v) {
    if (at < sizeof cart && cart[at] != v) cart[at] = v, unsaved = 1;
}
/* The emulator can't carry on after this, so it must not return. */
static jmp_buf broken;
static void failed(struct gb_s *g, const enum gb_error_e error, const uint16_t at) { longjmp(broken, 1); }

static void draw_line(struct gb_s *g, const uint8_t *line, const uint_fast8_t y) {
    static const uint32_t shades[4] = {0xe0f0c8, 0x90b870, 0x406850, 0x102028};
    uint32_t *out = pixels + y * SCALE * (W * SCALE);
    for (int x = 0; x < W; x++) {
        uint32_t c = shades[line[x] & 3];
        for (int i = 0; i < SCALE; i++) out[x * SCALE + i] = c;
    }
    for (int i = 1; i < SCALE; i++) memcpy(out + i * W * SCALE, out, W * SCALE * 4);
}

static void save_game(void) {
    size_t size = playing ? gb_get_save_size(&gb) : 0;
    if (!unsaved || !size) return;
    FILE *f = fopen(save_path, "w");
    if (f) fwrite(cart, 1, size, f), fclose(f);
    unsaved = 0, saved_at = now_ms();
}

static void open_sound(void) {
    int pieces = 6 << 16 | 11, format = AFMT_S16_LE, stereo = 2, rate = AUDIO_SAMPLE_RATE;
    if (dsp >= 0) return;
    dsp = open("/dev/dsp", O_WRONLY | O_NONBLOCK | O_CLOEXEC);
    if (dsp < 0) return;
    ioctl(dsp, SNDCTL_DSP_SETFRAGMENT, &pieces);
    ioctl(dsp, SNDCTL_DSP_SETFMT, &format);
    ioctl(dsp, SNDCTL_DSP_CHANNELS, &stereo);
    ioctl(dsp, SNDCTL_DSP_SPEED, &rate);
}

static const char *base(const char *path) {
    const char *slash = strrchr(path, '/');
    return slash ? slash + 1 : path;
}

/* The length of a name without its ending. */
static int stem(const char *name) {
    const char *dot = strrchr(name, '.');
    return dot ? dot - name : (int)strlen(name);
}

static int in_order(const void *a, const void *b) { return strcasecmp(base(a), base(b)); }

static void list(void) {
    const char *home = getenv("HOME") ? getenv("HOME") : "/root";
    char folder[300];
    count = 0;
    for (int i = 0; i < 2; i++) {
        snprintf(folder, sizeof folder, "%s%s", home, i ? "" : "/Game Boy");
        DIR *d = opendir(folder);
        struct dirent *e;
        while (d && (e = readdir(d)) && count < 64) {
            const char *dot = strrchr(e->d_name, '.');
            if (dot && (!strcasecmp(dot, ".gb") || !strcasecmp(dot, ".gbc")))
                snprintf(games[count++], sizeof *games, "%.200s/%.255s", folder, e->d_name);
        }
        if (d) closedir(d);
    }
    qsort(games, count, sizeof *games, in_order);
    if (chosen >= count) chosen = 0;
}

static void start(const char *path) {
    FILE *f = fopen(path, "r");
    free(rom), rom = 0, rom_size = 0;
    if (f) {
        fseek(f, 0, SEEK_END);
        rom_size = ftell(f);
        rewind(f);
        rom = malloc(rom_size + 1);
        rom_size = fread(rom, 1, rom_size, f);
        fclose(f);
    }
    enum gb_init_error_e error = GB_INIT_INVALID_CHECKSUM;
    /* The emulator trusts these two sizes in the header. */
    if (rom_size >= 0x8000 && rom[0x148] <= 8 && rom[0x149] <= 5) error = gb_init(&gb, read_rom, read_cart, write_cart, failed, 0);
    if (error || rom[0x143] == 0xc0) {
        strcpy(problem, error ? "This file won't run" : "Needs a Game Boy Color");
        redraw();
        return;
    }
    gb_init_lcd(&gb, draw_line);
    minigb_apu_audio_init(&apu);
    memset(cart, 0, sizeof cart);
    snprintf(save_path, sizeof save_path, "%s.sav", path);
    if ((f = fopen(save_path, "r"))) fread(cart, 1, sizeof cart, f), fclose(f);
    problem[0] = 0, unsaved = 0, playing = 1, frame = 0;
    began = due = now_ms();
    char title[300];
    snprintf(title, sizeof title, "%.*s", stem(base(path)), base(path));
    XStoreName(dpy, win, title);
    XDefineCursor(dpy, win, no_cursor);
    open_sound();
}

static void stop(void) {
    save_game();
    playing = 0, due = 0;
    if (dsp >= 0) close(dsp), dsp = -1;
    XStoreName(dpy, win, game.title);
    XUndefineCursor(dpy, win);
    list();
    redraw();
}

static void tick(void) {
    if (!playing) return;
    if (setjmp(broken)) {
        stop();
        strcpy(problem, "This game stopped working");
        return;
    }
    long long now = now_ms();
    /* A frame lasts 70224 of the 4194304 clock ticks in a second. */
    long long next = began + (frame + 1) * 70224000 / 4194304;
    if (now - next > 250) began = now - frame * 70224000 / 4194304, next = now;
    int late = now - next > 16 && frame % 4; /* Too slow: draw fewer frames. */
    gb.display.lcd_draw_line = late ? 0 : draw_line;
    gb_run_frame(&gb);
    if (dsp >= 0) {
        audio_sample_t sound[AUDIO_SAMPLES_TOTAL];
        minigb_apu_audio_callback(&apu, sound);
        if (write(dsp, sound, sizeof sound) < 0) {} /* full: skip it */
    }
    if (!late) {
        if (shared.shmaddr) XShmPutImage(dpy, win, gc, image, 0, 0, 0, 0, W * SCALE, H * SCALE, 0);
        else XPutImage(dpy, win, gc, image, 0, 0, 0, 0, W * SCALE, H * SCALE);
        XSync(dpy, 0);
    }
    frame++;
    due = began + (frame + 1) * 70224000 / 4194304;
    if (unsaved && now - saved_at > 2000) save_game();
}

static int pad_bit(KeySym k) {
    switch (k) {
    case XK_x: case XK_k: return JOYPAD_A;
    case XK_z: case XK_j: return JOYPAD_B;
    case XK_Shift_L: case XK_Shift_R: case XK_BackSpace: return JOYPAD_SELECT;
    case XK_Return: return JOYPAD_START;
    case XK_Right: case XK_d: return JOYPAD_RIGHT;
    case XK_Left: case XK_a: return JOYPAD_LEFT;
    case XK_Up: case XK_w: return JOYPAD_UP;
    case XK_Down: case XK_s: return JOYPAD_DOWN;
    }
    return 0;
}

static void key(KeySym k, int repeat) {
    if (playing) {
        if (k == XK_Escape) stop();
        else gb.direct.joypad &= ~pad_bit(k);
        return;
    }
    if (k == XK_Up && chosen > 0) chosen--;
    if (k == XK_Down && chosen < count - 1) chosen++;
    if (chosen < scroll) scroll = chosen;
    if (chosen >= scroll + SHOWN) scroll = chosen - SHOWN + 1;
    if ((k == XK_Return || k == XK_x) && !repeat && count) start(games[chosen]);
    redraw();
}

static void key_up(KeySym k) {
    if (playing) gb.direct.joypad |= pad_bit(k);
}

static void press(int x, int y, int b) {
    if (playing || b != 1) return;
    if (y < 30 && x > game.width - 70) {
        int most = count > SHOWN ? count - SHOWN : 0;
        scroll += x > game.width - 38 ? SHOWN : -SHOWN;
        scroll = scroll < 0 ? 0 : scroll > most ? most : scroll;
        chosen = scroll;
        redraw();
    } else if (y >= LIST_Y && y < LIST_Y + SHOWN * ROW && (y - LIST_Y) / ROW + scroll < count) {
        chosen = (y - LIST_Y) / ROW + scroll;
        start(games[chosen]);
    }
}

static void draw(void) {
    if (playing) {
        /* The next frame covers the window. */
        XSetForeground(dpy, gc, BLACK);
        XFillRectangle(dpy, page, gc, 0, 0, game.width, game.height);
        return;
    }
    fill(GREY, 0, 0, game.width, game.height);
    text_at(BLACK, 16, 12, 20, count ? "Choose a game" : "No games found");
    if (count > SHOWN) {
        button(game.width - 70, 6, 28, 28, "<", 0);
        button(game.width - 38, 6, 28, 28, ">", 0);
    }
    for (int i = 0; i < SHOWN && i + scroll < count; i++) {
        const char *name = base(games[i + scroll]);
        char s[36];
        int length = stem(name);
        snprintf(s, sizeof s, "%.*s", length < 34 ? length : 34, name);
        int on = i + scroll == chosen;
        fill(on ? NAVY : WHITE, 10, LIST_Y + i * ROW, game.width - 20, ROW - 2);
        text_at(on ? WHITE : BLACK, 16, 20, LIST_Y + i * ROW + ROW / 2 - 1, s);
    }
    text(BLACK, 16, game.width / 2, game.height - 17, problem[0] ? problem : "Add .gb files to Home");
}

static int shm_failed;
static int no_shm(Display *d, XErrorEvent *e) { return shm_failed = 1; }

int main(int argc, char **argv) {
    int width = W * SCALE, height = H * SCALE;
    game.name = "gameboy", game.title = "Game Boy", game.width = width, game.height = height;
    game.draw = draw, game.press = press, game.key = key, game.key_up = key_up, game.tick = tick;
    open_window();
    if (XShmQueryExtension(dpy)) {
        image = XShmCreateImage(dpy, DefaultVisual(dpy, 0), DefaultDepth(dpy, 0), ZPixmap, 0, &shared, width, height);
        shared.shmid = shmget(IPC_PRIVATE, width * height * 4, IPC_CREAT | 0600);
        shared.shmaddr = image->data = shmat(shared.shmid, 0, 0);
        XErrorHandler usual = XSetErrorHandler(no_shm);
        XShmAttach(dpy, &shared);
        XSync(dpy, 0);
        XSetErrorHandler(usual);
        shmctl(shared.shmid, IPC_RMID, 0);
    }
    if (!image || shm_failed) {
        shared.shmaddr = 0;
        image = XCreateImage(dpy, DefaultVisual(dpy, 0), DefaultDepth(dpy, 0), ZPixmap, 0, malloc(width * height * 4), width, height, 32, 0);
    }
    pixels = (uint32_t *)image->data;
    Pixmap empty = XCreateBitmapFromData(dpy, win, "", 1, 1);
    no_cursor = XCreatePixmapCursor(dpy, empty, empty, &(XColor){0}, &(XColor){0}, 0, 0);
    atexit(save_game);
    list();
    if (argc > 1) start(argv[1]);
    run();
}
