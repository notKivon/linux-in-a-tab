/* Doom's window, keyboard and mouse. Replaces doomgeneric_xlib.c, and the slow
 * part of i_video.c.
 *
 * The window is 640 by 480: Doom's 320 by 200 picture was made for screens that
 * showed it a fifth taller. The web page zooms in to fill the screen with it.
 *
 * To let the player keep turning, the web page moves the pointer off one side
 * of the window and back on at the other. */
#include <X11/XKBlib.h>
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/extensions/XShm.h>
#include <X11/keysym.h>
#include <ctype.h>
#include <stdio.h>
#include <string.h>
#include <sys/ipc.h>
#include <sys/shm.h>
#include <time.h>
#include <unistd.h>

#include "d_event.h"
#include "doomgeneric.h"
#include "doomkeys.h"
#include "i_system.h"
#include "i_video.h"

enum { W = 640, H = 480, TURN = 4 };

extern struct color colors[256];
extern boolean menuactive;

static Display *dpy;
static Window win;
static GC gc;
static XImage *image;
static XShmSegmentInfo shared;
static Atom closing;
static int last_x = -1, last_y, moved_x, moved_y, buttons;
static struct { unsigned char key, down; } queue[256];
static unsigned char head, tail, held[256];

static unsigned char translate(KeySym k)
{
    if (k >= XK_F1 && k <= XK_F10)
        return KEY_F1 + (k - XK_F1);
    switch (k) {
    case XK_F11: return KEY_F11;
    case XK_F12: return KEY_F12;
    case XK_Return: case XK_KP_Enter: return KEY_ENTER;
    case XK_Escape: return KEY_ESCAPE;
    case XK_Tab: return KEY_TAB;
    case XK_BackSpace: return KEY_BACKSPACE;
    case XK_Left: return KEY_LEFTARROW;
    case XK_Right: return KEY_RIGHTARROW;
    case XK_Up: return KEY_UPARROW;
    case XK_Down: return KEY_DOWNARROW;
    case XK_Control_L: case XK_Control_R: return KEY_FIRE;
    case XK_Shift_L: case XK_Shift_R: return KEY_RSHIFT;
    case XK_Alt_L: case XK_Alt_R: return KEY_RALT;
    case XK_Pause: return KEY_PAUSE;
    }
    return k < 128 ? tolower(k) : 0;
}

/* Extra keys for playing. Only used in the game itself, so that menus, saved
 * game names and cheats still get the letters. */
int DG_Alias(int key)
{
    switch (key) {
    case 'w': return KEY_UPARROW;
    case 's': return KEY_DOWNARROW;
    case 'a': case ',': return KEY_STRAFE_L;
    case 'd': case '.': return KEY_STRAFE_R;
    case 'e': case ' ': return KEY_USE;
    }
    return key;
}

static void add_key(int down, unsigned char key)
{
    if (!key)
        return;
    held[key] = down;
    queue[head].key = key;
    queue[head++].down = down;
}

static int shm_failed;
static int no_shm(Display *d, XErrorEvent *e) { return shm_failed = 1; }

void DG_Init(void)
{
    if (!(dpy = XOpenDisplay(NULL)))
        I_Error("No display");
    int screen = DefaultScreen(dpy), depth = DefaultDepth(dpy, screen);
    win = XCreateSimpleWindow(dpy, DefaultRootWindow(dpy),
        (DisplayWidth(dpy, screen) - W) / 2, (DisplayHeight(dpy, screen) - H - 48) / 2, W, H, 0, 0, 0);
    XSetClassHint(dpy, win, &(XClassHint){ "doom", "Doom" });
    XSizeHints size = { .flags = PMinSize | PMaxSize | USPosition, .min_width = W, .max_width = W, .min_height = H, .max_height = H };
    XSetWMNormalHints(dpy, win, &size);
    XSelectInput(dpy, win, KeyPressMask | KeyReleaseMask | PointerMotionMask | ButtonPressMask | ButtonReleaseMask
        | EnterWindowMask | FocusChangeMask | StructureNotifyMask);
    closing = XInternAtom(dpy, "WM_DELETE_WINDOW", 0);
    XSetWMProtocols(dpy, win, &closing, 1);
    XkbSetDetectableAutoRepeat(dpy, 1, 0);
    char none[1] = { 0 };
    Pixmap empty = XCreateBitmapFromData(dpy, win, none, 1, 1);
    XColor black = { 0 };
    XDefineCursor(dpy, win, XCreatePixmapCursor(dpy, empty, empty, &black, &black, 0, 0));
    gc = XCreateGC(dpy, win, 0, NULL);
    XMapWindow(dpy, win);
    for (XEvent e = { 0 }; e.type != MapNotify;)
        XNextEvent(dpy, &e);
    if (XShmQueryExtension(dpy)) {
        image = XShmCreateImage(dpy, DefaultVisual(dpy, screen), depth, ZPixmap, NULL, &shared, W, H);
        shared.shmid = shmget(IPC_PRIVATE, W * H * 4, IPC_CREAT | 0600);
        shared.shmaddr = image->data = shmat(shared.shmid, NULL, 0);
        XErrorHandler usual = XSetErrorHandler(no_shm);
        XShmAttach(dpy, &shared);
        XSync(dpy, 0);
        XSetErrorHandler(usual);
        shmctl(shared.shmid, IPC_RMID, NULL);
    }
    if (!image || shm_failed) {
        shared.shmaddr = NULL;
        image = XCreateImage(dpy, DefaultVisual(dpy, screen), depth, ZPixmap, 0, malloc(W * H * 4), W, H, 32, 0);
    }
}

static void post_mouse(void)
{
    event_t event = { .type = ev_mouse, .data1 = buttons, .data2 = moved_x * TURN };
    /* Moving the mouse forward should not walk, only move through menus. */
    event.data3 = menuactive ? -moved_y : 0;
    if (menuactive)
        event.data2 = moved_x;
    moved_x = moved_y = 0;
    D_PostEvent(&event);
}

/* The shorter way round from one side of the window to the other. */
static int distance(int from, int to, int size)
{
    int d = to - from;
    return d > size / 2 ? d - size : d < -size / 2 ? d + size : d;
}

static void read_events(void)
{
    static const int bits[] = { 0, 1, 0, 0, 8, 16 }; /* the wheel changes weapon */
    while (XPending(dpy)) {
        XEvent e;
        XNextEvent(dpy, &e);
        switch (e.type) {
        case KeyPress:
        case KeyRelease:
            add_key(e.type == KeyPress, translate(XkbKeycodeToKeysym(dpy, e.xkey.keycode, 0, 0)));
            break;
        case EnterNotify:
            last_x = -1;
            break;
        case MotionNotify:
            if (last_x >= 0) {
                moved_x += distance(last_x, e.xmotion.x, W);
                moved_y += distance(last_y, e.xmotion.y, H);
            }
            last_x = e.xmotion.x;
            last_y = e.xmotion.y;
            break;
        case ButtonPress:
        case ButtonRelease: {
            unsigned b = e.xbutton.button;
            if (b == 3)
                add_key(e.type == ButtonPress, ' ');
            if (b > 5 || !bits[b])
                break;
            buttons = e.type == ButtonPress ? buttons | bits[b] : buttons & ~bits[b];
            post_mouse();
            break;
        }
        case FocusOut:
            /* Whatever is held will be let go somewhere else. Doom takes only
             * one of these at a time, so send no more than it needs. */
            for (int k = 1; k < 256; k++)
                if (held[k])
                    add_key(0, k);
            buttons = 0;
            post_mouse();
            break;
        case ClientMessage:
            if ((Atom)e.xclient.data.l[0] == closing)
                I_Quit();
            break;
        }
    }
    if (moved_x || moved_y)
        post_mouse();
}

int DG_GetKey(int *pressed, unsigned char *key)
{
    if (head == tail)
        read_events();
    if (head == tail)
        return 0;
    *pressed = queue[tail].down;
    *key = queue[tail++].key;
    return 1;
}

/* Draws Doom's 320 by 200 picture at twice the width and 2.4 times the height. */
void I_FinishUpdate(void)
{
    uint64_t pairs[256];
    for (int i = 0; i < 256; i++) {
        uint32_t c = colors[i].r << 16 | colors[i].g << 8 | colors[i].b;
        pairs[i] = (uint64_t)c << 32 | c;
    }
    for (int y = 0, to = 0; y < SCREENHEIGHT; y++) {
        const byte *in = I_VideoBuffer + y * SCREENWIDTH;
        uint64_t *row = (uint64_t *)(image->data + to * W * 4), *out = row;
        for (int x = 0; x < SCREENWIDTH; x += 4, out += 4, in += 4) {
            out[0] = pairs[in[0]];
            out[1] = pairs[in[1]];
            out[2] = pairs[in[2]];
            out[3] = pairs[in[3]];
        }
        int end = (y + 1) * H / SCREENHEIGHT;
        while (++to < end)
            memcpy(image->data + to * W * 4, row, W * 4);
    }
    if (shared.shmaddr)
        XShmPutImage(dpy, win, gc, image, 0, 0, 0, 0, W, H, 0);
    else
        XPutImage(dpy, win, gc, image, 0, 0, 0, 0, W, H);
    /* Waiting for each frame keeps them from piling up. */
    XSync(dpy, 0);
}

void DG_DrawFrame(void) {}

void DG_SleepMs(uint32_t ms) { usleep(ms * 1000); }

uint32_t DG_GetTicksMs(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

void DG_SetWindowTitle(const char *title) { XStoreName(dpy, win, title); }

int main(int argc, char **argv)
{
    doomgeneric_Create(argc, argv);
    for (;;)
        doomgeneric_Tick();
}
