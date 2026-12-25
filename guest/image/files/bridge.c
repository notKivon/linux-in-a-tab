// Talks to the web page over a virtio console, /dev/hvc0.
//
//   bridge              waits for files dropped on the page, and other requests
//   download FILE...    sends files to the browser
//
// Every message is a type, a 32-bit length and that many bytes. A file is an F
// message with its name, D messages with its contents, and an empty E message, or
// X if it was cut short.
#include <errno.h>
#include <fcntl.h>
#include <libgen.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>

#define DEVICE "/dev/hvc0"
#define HOME "/root"
#define MOST 65536

static int port;
static unsigned char data[MOST + 1];
static unsigned char message[5 + MOST];

static void open_port(void)
{
    port = open(DEVICE, O_RDWR | O_NOCTTY | O_CLOEXEC);
    if (port < 0) {
        perror(DEVICE);
        exit(1);
    }
    struct termios t;
    tcgetattr(port, &t);
    cfmakeraw(&t);
    tcsetattr(port, TCSANOW, &t);
}

static int write_all(int fd, const void *from, size_t n)
{
    for (const char *p = from; n > 0;) {
        ssize_t done = write(fd, p, n);
        if (done < 0 && errno == EINTR)
            continue;
        if (done <= 0)
            return -1;
        p += done;
        n -= done;
    }
    return 0;
}

static void read_all(void *to, size_t n)
{
    for (char *p = to; n > 0;) {
        ssize_t done = read(port, p, n);
        if (done < 0 && errno == EINTR)
            continue;
        if (done <= 0)
            exit(1);
        p += done;
        n -= done;
    }
}

static void send_message(char type, const void *from, uint32_t n)
{
    unsigned char head[5] = { type, n, n >> 8, n >> 16, n >> 24 };
    memcpy(message, head, 5);
    memcpy(message + 5, from, n);
    // Other programs write here too. Linux keeps a single write in one piece, as
    // long as no signal, such as Ctrl+C, cuts it short.
    sigset_t all, before;
    sigfillset(&all);
    sigprocmask(SIG_BLOCK, &all, &before);
    if (write_all(port, message, 5 + n)) {
        perror("download");
        exit(1);
    }
    sigprocmask(SIG_SETMASK, &before, NULL);
}

static int download(const char *path)
{
    struct stat s;
    FILE *in;
    char name[256];
    char *real = realpath(path, NULL);
    if (!real || stat(real, &s)) {
        perror(path);
        free(real);
        return 1;
    }
    if (!S_ISREG(s.st_mode) && !S_ISDIR(s.st_mode)) {
        fprintf(stderr, "%s: not a file or folder\n", path);
        free(real);
        return 1;
    }
    char *copy = strdup(real);
    snprintf(name, sizeof name - 8, "%s", basename(copy));
    free(copy);
    int is_folder = S_ISDIR(s.st_mode);
    if (is_folder) {
        // Folders are sent as an archive.
        if (!strcmp(real, "/"))
            strcpy(name, "disk");
        strcat(name, ".tar.gz");
        int ends[2];
        if (pipe(ends))
            return 1;
        if (fork() == 0) {
            copy = strdup(real);
            char *parent = dirname(copy);
            dup2(ends[1], 1);
            close(ends[0]);
            close(ends[1]);
            char *leaf = strrchr(real, '/') + 1;
            execlp("tar", "tar", "czf", "-", "-C", parent, *leaf ? leaf : ".", NULL);
            _exit(1);
        }
        close(ends[1]);
        in = fdopen(ends[0], "r");
    } else {
        in = fopen(real, "r");
    }
    free(real);
    if (!in) {
        perror(path);
        return 1;
    }
    send_message('F', name, strlen(name));
    size_t n;
    while ((n = fread(data, 1, MOST, in)) > 0)
        send_message('D', data, n);
    int failed = ferror(in);
    fclose(in);
    if (is_folder) {
        int status = 1;
        wait(&status);
        failed |= status != 0;
    }
    if (failed) {
        fprintf(stderr, "%s: could not be read\n", path);
        send_message('X', "", 0);
        return 1;
    }
    send_message('E', "", 0);
    return 0;
}

// Picks a name in the home folder that is not taken.
static int create(const char *wanted, char *path, size_t size)
{
    const char *dot = strrchr(wanted, '.');
    int stem = dot && dot != wanted ? dot - wanted : (int)strlen(wanted);
    for (int i = 1; i < 1000; i++) {
        if (i == 1)
            snprintf(path, size, HOME "/%s", wanted);
        else
            snprintf(path, size, HOME "/%.*s (%d)%s", stem, wanted, i, wanted + stem);
        int fd = open(path, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0644);
        if (fd >= 0 || errno != EEXIST)
            return fd;
    }
    return -1;
}

static void serve(void)
{
    char path[512] = "";
    int file = -1;
    signal(SIGCHLD, SIG_IGN);
    for (;;) {
        unsigned char head[5];
        read_all(head, 5);
        uint32_t n = head[1] | head[2] << 8 | head[3] << 16 | (uint32_t)head[4] << 24;
        if (n > MOST)
            exit(1);
        read_all(data, n);
        data[n] = 0;
        switch (head[0]) {
        case 'F':
            if (file >= 0) {
                close(file);
                unlink(path);
            }
            for (unsigned char *p = data; *p; p++)
                if (*p == '/' || *p < 32)
                    *p = '_';
            if (!strcmp((char *)data, ".") || !strcmp((char *)data, "..") || !data[0])
                strcpy((char *)data, "file");
            file = create((char *)data, path, sizeof path);
            if (file < 0)
                send_message('N', strerror(errno), strlen(strerror(errno)));
            break;
        case 'D':
            if (file >= 0 && write_all(file, data, n)) {
                send_message('N', strerror(errno), strlen(strerror(errno)));
                close(file);
                unlink(path);
                file = -1;
            }
            break;
        case 'E':
            if (file >= 0) {
                close(file);
                file = -1;
                send_message('Y', path, strlen(path));
            }
            break;
        case 'X':
            if (file >= 0) {
                close(file);
                unlink(path);
                file = -1;
            }
            break;
        case 'T': {
            // The clock stops while the page is closed.
            long long ms = atoll((char *)data);
            struct timeval now = { ms / 1000, ms % 1000 * 1000 };
            settimeofday(&now, NULL);
            break;
        }
        case 'O':
            // Opens a program on the desktop.
            if (fork() == 0) {
                signal(SIGCHLD, SIG_DFL);
                setsid();
                setenv("HOME", HOME, 1);
                setenv("USER", "root", 1);
                setenv("DISPLAY", ":0", 1);
                setenv("PATH", "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin", 1);
                if (chdir(HOME) == 0)
                    execl("/bin/sh", "sh", "-c", data, NULL);
                _exit(1);
            }
            break;
        case 'R':
            if (fork() == 0) {
                execlp("reboot", "reboot", NULL);
                _exit(1);
            }
            break;
        }
    }
}

int main(int argc, char **argv)
{
    if (strstr(argv[0], "download") == NULL) {
        open_port();
        serve();
    }
    if (argc < 2) {
        fprintf(stderr, "usage: download FILE...\nSends files to your computer.\n");
        return 1;
    }
    open_port();
    // Two downloads at once would mix up their files.
    int lock = open("/run/download.lock", O_CREAT | O_RDWR, 0600);
    flock(lock, LOCK_EX);
    int failed = 0;
    for (int i = 1; i < argc; i++)
        failed |= download(argv[i]);
    return failed;
}
