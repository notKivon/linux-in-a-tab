FROM alpine:3.25 AS programs
RUN apk add --no-cache gcc make musl-dev linux-headers libx11-dev libxext-dev git
COPY files/mines.c /src/
RUN gcc -O2 -Wall -o /usr/bin/mines /src/mines.c -lX11
COPY files/bridge.c /src/
RUN gcc -O2 -Wall -o /usr/bin/bridge /src/bridge.c
RUN git clone -q https://github.com/ozkl/doomgeneric /src/doom && cd /src/doom && git checkout -q e257a09527062bfb986b6e5e0780839b6cbd5b71
COPY files/doom-sound.c /src/doom/doomgeneric/sound.c
RUN cd /src/doom/doomgeneric && sed -i '/SDL_mixer.h/d' i_sound.c \
 && sed -i 's/i_sound.o/i_sound.o sound.o/; s/^OBJDIR=.*/OBJDIR=objects/' Makefile && mkdir -p objects \
 && make -j8 CC=gcc CFLAGS="-O2 -std=gnu17 -w -DNORMALUNIX -DLINUX -D_DEFAULT_SOURCE -DFEATURE_SOUND" && cp doomgeneric /usr/bin/doom-engine

FROM alpine:3.25 AS no-gl
RUN apk add --no-cache abuild gcc musl-dev binutils fox
COPY files/no-gl.sh /
RUN sh /no-gl.sh /usr/lib/libFOX-1.6.so.0

FROM alpine:3.25
COPY --from=no-gl /no-gl.apk /
RUN apk add --no-cache --allow-untrusted /no-gl.apk xorg-server xf86-video-fbdev xf86-input-evdev xinit xrdb xset xsetroot \
    icewm xterm xfe xfe-xfw xfe-xfi xcalc xclock xeyes font-terminus font-dejavu font-misc-misc font-adobe-100dpi \
    htop fastfetch nano less python3 lua5.4 tcc tcc-dev musl-dev \
    dillo curl mpg123 alsa-lib \
    micro-tetris tty-solitaire nethack freedoom ncurses-terminfo \
 && rm /no-gl.apk && ! find / -xdev -name 'libLLVM*' | grep .
COPY --from=programs /usr/bin/mines /usr/bin/doom-engine /usr/bin/bridge /usr/bin/
COPY files/inittab /etc/inittab
COPY files/xorg.conf files/Xresources files/session /etc/X11/
COPY files/rc.boot /etc/rc.boot
COPY files/desktop /usr/bin/desktop
COPY files/menu files/toolbar files/preferences files/prefoverride files/winoptions /etc/icewm/
COPY files/profile /etc/profile
COPY files/doom /usr/bin/doom
COPY files/xferc /root/.config/xfe/xferc
COPY ["files/send-to-computer", "/root/.config/xfe/scripts/Send to your computer"]
COPY files/start.html /usr/share/start.html
COPY files/resolv.conf /etc/resolv.conf.default
RUN ln -s bridge /usr/bin/download && chmod +x /root/.config/xfe/scripts/* \
 && sed -i 's|^#\?start_page=.*||; s|^#\?home=.*||' /etc/dillo/dillorc \
 && printf 'start_page="file:/usr/share/start.html"\nhome="file:/usr/share/start.html"\n' >> /etc/dillo/dillorc
RUN chmod +x /etc/rc.boot /usr/bin/desktop /etc/X11/session /usr/bin/doom \
 && echo 'Theme="win95/default.theme"' > /etc/icewm/theme \
 && echo "/dev/vda / ext4 defaults 0 1" > /etc/fstab \
 && : > /etc/motd && passwd -d root
# The font cache is only valid if the folders keep the exact times it recorded,
# and image layers store whole seconds.
RUN find /usr/share/fonts -exec touch -d @1700000000 {} + && fc-cache -f
# Fail here, not at run time, if a program in the menu is missing.
RUN for p in xterm xfe xfw xcalc xclock mines doom-engine tetris ttysolitaire nethack xeyes htop fastfetch dillo download mpg123; do \
      command -v $p >/dev/null || { echo "missing: $p"; exit 1; }; done; \
    test -f /usr/share/games/doom/freedoom1.wad
# Nor may a program need something from OpenGL that the stand-in lacks.
RUN for p in xfe xfw xfi dillo Xorg; do \
      ldd "$(command -v $p || echo /usr/libexec/$p)" 2>&1 | grep -iE "error|not found" && exit 1; done; true
