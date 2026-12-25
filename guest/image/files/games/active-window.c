/* Tells the web page which window is in use, so that it can zoom in on a game
 * and show buttons for it. Each message is the name of the program, then where
 * its window is, then the thickness of its frame: left, right, top, bottom. It
 * repeats every two seconds, for pages that have just been refreshed. */
#include <X11/Xatom.h>
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/file.h>
#include <termios.h>
#include <unistd.h>

static Display *dpy;
static Atom active, extents;

static int ignore(Display *d, XErrorEvent *e) { return 0; } /* Windows can close at any time. */

static int longs(Window w, Atom name, Atom type, long *out, int want) {
    Atom real;
    int format;
    unsigned long n = 0, rest;
    unsigned char *data = 0;
    if (XGetWindowProperty(dpy, w, name, 0, want, 0, type, &real, &format, &n, &rest, &data) || !data) return 0;
    int good = format == 32 && n >= (unsigned long)want;
    if (good) memcpy(out, data, want * sizeof *out);
    XFree(data);
    return good;
}

static void send(int port, const char *s) {
    uint32_t n = strlen(s);
    unsigned char message[256] = {'W', n, n >> 8, n >> 16, n >> 24};
    memcpy(message + 5, s, n);
    int lock = open("/run/download.lock", O_CREAT | O_RDWR | O_CLOEXEC, 0600);
    /* Skip a turn if a download is using the connection. */
    if (flock(lock, LOCK_EX | LOCK_NB) == 0 && write(port, message, n + 5) < 0) {}
    close(lock);
}

int main(void) {
    int port = open("/dev/hvc0", O_WRONLY | O_NOCTTY | O_CLOEXEC);
    if (port < 0 || !(dpy = XOpenDisplay(0))) return 1;
    struct termios t;
    tcgetattr(port, &t);
    cfmakeraw(&t);
    tcsetattr(port, TCSANOW, &t);
    XSetErrorHandler(ignore);
    Window root = DefaultRootWindow(dpy), watched = 0;
    active = XInternAtom(dpy, "_NET_ACTIVE_WINDOW", 0);
    extents = XInternAtom(dpy, "_NET_FRAME_EXTENTS", 0);
    XSelectInput(dpy, root, PropertyChangeMask);
    for (;;) {
        XEvent e;
        while (XPending(dpy)) XNextEvent(dpy, &e);
        long id = 0, frame[4] = {0};
        char s[160] = "";
        longs(root, active, XA_WINDOW, &id, 1);
        if (id && (Window)id != watched) XSelectInput(dpy, id, StructureNotifyMask);
        watched = id;
        XWindowAttributes a;
        XClassHint class = {0};
        Window child;
        int x, y;
        if (id && XGetWindowAttributes(dpy, id, &a) && a.map_state == IsViewable && XGetClassHint(dpy, id, &class) &&
            XTranslateCoordinates(dpy, id, root, 0, 0, &x, &y, &child)) {
            longs(id, extents, XA_CARDINAL, frame, 4);
            snprintf(s, sizeof s, "%.60s %d %d %d %d %ld %ld %ld %ld", class.res_name, x, y, a.width, a.height,
                     frame[0], frame[1], frame[2], frame[3]);
        }
        if (class.res_name) XFree(class.res_name);
        if (class.res_class) XFree(class.res_class);
        send(port, s);
        if (!XPending(dpy)) poll(&(struct pollfd){ConnectionNumber(dpy), POLLIN, 0}, 1, 2000);
    }
}
