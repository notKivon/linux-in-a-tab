FROM alpine:3.25 AS programs
RUN apk add --no-cache gcc make musl-dev libx11-dev libxext-dev git
COPY files/mines.c /src/
RUN gcc -O2 -Wall -o /usr/bin/mines /src/mines.c -lX11
RUN git clone -q https://github.com/ozkl/doomgeneric /src/doom && cd /src/doom && git checkout -q e257a09527062bfb986b6e5e0780839b6cbd5b71 \
 && cd doomgeneric \
 && sed -i -e 's|#include <X11/Xlib.h>|&\n#include <X11/Xutil.h>|' \
      -e 's|^ *XMapWindow(.*|    XSetClassHint(s_Display, s_Window, \&(XClassHint){"doom", "Doom"});\n&|' doomgeneric_xlib.c \
 && grep -q XSetClassHint doomgeneric_xlib.c \
 && make -j4 CC=gcc CFLAGS="-O2 -std=gnu17 -w -DNORMALUNIX -DLINUX -D_DEFAULT_SOURCE" && cp doomgeneric /usr/bin/doom-engine

FROM alpine:3.25
RUN apk add --no-cache xorg-server xf86-video-fbdev xf86-input-evdev xinit xrdb xset xsetroot \
    icewm xterm xfe xfe-xfw xfe-xfi xcalc xclock xeyes font-terminus font-dejavu font-misc-misc font-adobe-100dpi \
    htop fastfetch nano less python3 lua5.4 tcc tcc-dev musl-dev \
    micro-tetris tty-solitaire nethack freedoom ncurses-terminfo
COPY --from=programs /usr/bin/mines /usr/bin/doom-engine /usr/bin/
COPY files/inittab /etc/inittab
COPY files/xorg.conf files/Xresources files/session /etc/X11/
COPY files/rc.boot /etc/rc.boot
COPY files/desktop /usr/bin/desktop
COPY files/menu files/toolbar files/preferences files/prefoverride files/winoptions /etc/icewm/
COPY files/icons/ /usr/share/icewm/icons/
COPY files/profile /etc/profile
COPY files/doom /usr/bin/doom
COPY files/xferc /root/.config/xfe/xferc
RUN chmod +x /etc/rc.boot /usr/bin/desktop /etc/X11/session /usr/bin/doom \
 && echo 'Theme="win95/default.theme"' > /etc/icewm/theme \
 && echo "/dev/vda / ext4 defaults 0 1" > /etc/fstab \
 && : > /etc/motd && passwd -d root
# The font cache is only valid if the folders keep the exact times it recorded,
# and image layers store whole seconds.
RUN find /usr/share/fonts -exec touch -d @1700000000 {} + && fc-cache -f
# Fail here, not at run time, if a program in the menu is missing.
RUN for p in xterm xfe xfw xcalc xclock mines doom-engine tetris ttysolitaire nethack xeyes htop fastfetch; do \
      command -v $p >/dev/null || { echo "missing: $p"; exit 1; }; done; \
    test -f /usr/share/games/doom/freedoom1.wad
