FROM alpine:3.25 AS programs
RUN apk add --no-cache gcc make musl-dev linux-headers libx11-dev libxext-dev libxft-dev git curl
COPY files/games/ files/bridge.c files/doom-sound.c /src/
# Peanut-GB, a Game Boy emulator.
RUN cd /src && commit=d0bcca771c83a2638c93a9ae61f3d51f226dc905 \
 && for f in peanut_gb.h examples/sdl2/minigb_apu/minigb_apu.h examples/sdl2/minigb_apu/minigb_apu.c; do \
      curl -sSfLO --retry 5 --retry-all-errors https://cdn.jsdelivr.net/gh/deltabeard/Peanut-GB@$commit/$f || exit 1; done
RUN cd /src && mkdir /games && cc="gcc -O2 -Wall" && set -e \
 && for g in 2048 active-window bridge mines snake solitaire tetris; do $cc -o /games/$g $g.c -lX11; done \
 && $cc -I/usr/include/freetype2 -o /games/chess chess.c -lX11 -lXft -lfontconfig \
 && gcc -O3 -w -DMINIGB_APU_AUDIO_FORMAT_S16SYS -DAUDIO_SAMPLE_RATE=22050 -o /games/gameboy gameboy.c minigb_apu.c -lX11 -lXext
RUN git clone -q https://github.com/ozkl/doomgeneric /src/doom && cd /src/doom && git checkout -q e257a09527062bfb986b6e5e0780839b6cbd5b71 \
 && git apply ../doom.patch && cd doomgeneric && cp /src/doom-x11.c doomgeneric_xlib.c && cp /src/doom-sound.c sound.c \
 && sed -i '/SDL_mixer.h/d' i_sound.c \
 && sed -i 's/i_sound.o/i_sound.o sound.o/; s/^OBJDIR=.*/OBJDIR=objects/' Makefile && mkdir -p objects \
 && make -j8 CC=gcc CFLAGS="-O2 -std=gnu17 -w -DNORMALUNIX -DLINUX -D_DEFAULT_SOURCE -DFEATURE_SOUND" LIBS="-lm -lX11 -lXext" && cp doomgeneric /games/doom-engine
# Freely licensed Game Boy games, from the Homebrew Hub collection.
RUN mkdir "/gb" && cd /gb && commit=d345ef2a03a97ede6977c7130e7055e065afa87d \
 && get() { curl -sSfL --retry 5 --retry-all-errors -o "$1" https://cdn.jsdelivr.net/gh/gbdev/database@$commit/entries/$2 \
      && echo "$3  $1" | sha256sum -c; } \
 && get "Libbet and the Magic Floor.gb" libbet/libbet.gb 079d161bf2bff4f3baec01339b4f6f02ff6f966c69456885a165b97aac11fa12 \
 && get "PostBot.gb" postbot/PostBot.gb 65824d3d7df8003f19923b38055a0660c20542cc363894091da661d9d49d13ad \
 && get "Renegade Rush.gb" renegade-rush/RenegadeRush.gb 0511a3de1bb59a5bd8bcf4e1463df7ea03a2aae66f30542b85ee51aa25f527a6 \
 && get "Tobu Tobu Girl.gb" tobutobugirl/tobu.gb 5d3871cae77db2287807e8914fd21f76203e73aa3fec20955489d45cb4571d8f

FROM alpine:3.25 AS no-gl
RUN apk add --no-cache abuild gcc musl-dev binutils fox
COPY files/no-gl.sh /
RUN sh /no-gl.sh /usr/lib/libFOX-1.6.so.0

FROM alpine:3.25 AS nethack
RUN apk add --no-cache alpine-sdk ncurses-dev linux-headers lua5.4-dev groff curl
COPY files/nethack.sh /
RUN sh /nethack.sh

FROM alpine:3.25 AS icewm
RUN apk add --no-cache alpine-sdk curl alsa-lib-dev cmake fribidi-dev glib-dev imlib2-dev intltool libao-dev \
    librsvg-dev libsm-dev libsndfile-dev libxcomposite-dev libxcursor-dev libxdamage-dev libxft-dev libxinerama-dev \
    libxpm-dev libxrandr-dev libxres-dev markdown perl samurai
COPY files/icewm.sh files/menu-scroll.patch /
RUN sh /icewm.sh

FROM alpine:3.25
COPY --from=no-gl /no-gl.apk /
COPY --from=nethack /nethack.apk /
COPY --from=icewm /icewm.apk /
RUN apk add --no-cache --allow-untrusted /no-gl.apk /nethack.apk /icewm.apk xorg-server xf86-video-fbdev xf86-input-evdev xinit xrdb xset xsetroot \
    xterm xfe xfe-xfw xfe-xfi xcalc xclock xeyes font-terminus font-dejavu font-misc-misc font-adobe-100dpi \
    htop fastfetch nano less python3 lua5.4 tcc tcc-dev musl-dev \
    dillo curl mpg123 alsa-lib \
    brogue gnuchess libxft freedoom ncurses-terminfo \
 && rm /no-gl.apk /nethack.apk /icewm.apk && ! find / -xdev -name 'libLLVM*' | grep .
COPY --from=programs /games/ /usr/bin/
COPY --from=programs ["/gb/", "/root/Game Boy/"]
COPY files/inittab /etc/inittab
COPY files/xorg.conf files/Xresources files/session /etc/X11/
COPY files/rc.boot /etc/rc.boot
COPY files/desktop /usr/bin/desktop
COPY files/menu files/toolbar files/preferences files/prefoverride files/winoptions /etc/icewm/
COPY files/icons/ /usr/share/icewm/icons/
COPY files/profile /etc/profile
COPY files/doom /usr/bin/doom
COPY files/xferc /root/.config/xfe/xferc
COPY ["files/send-to-computer", "/root/.config/xfe/scripts/Send to your computer"]
COPY files/start.html /usr/share/start.html
COPY files/resolv.conf /etc/resolv.conf.default
RUN ln -s bridge /usr/bin/download && chmod +x /root/.config/xfe/scripts/* \
 && sed -i 's|^#\?start_page=.*||; s|^#\?home=.*||' /etc/dillo/dillorc \
 && printf 'start_page="file:/usr/share/start.html"\nhome="file:/usr/share/start.html"\n' >> /etc/dillo/dillorc
# The relay fetches packages itself, over HTTPS (worker/relay.js).
RUN chmod +x /etc/rc.boot /usr/bin/desktop /etc/X11/session /usr/bin/doom \
 && echo 'Theme="win95/default.theme"' > /etc/icewm/theme \
 && echo "/dev/vda / ext4 defaults 0 1" > /etc/fstab \
 && sed -i s/https:/http:/ /etc/apk/repositories \
 && : > /etc/motd && passwd -d root
# The font cache is only valid if the folders keep the exact times it recorded,
# and image layers store whole seconds.
RUN find /usr/share/fonts -exec touch -d @1700000000 {} + && fc-cache -f
# Fail here, not at run time, if a program in the menu is missing.
RUN for p in xterm xfe xfw xcalc xclock xeyes htop fastfetch dillo download mpg123 \
      2048 active-window brogue chess doom-engine gameboy gnuchess mines nethack snake solitaire tetris; do \
      command -v $p >/dev/null || { echo "missing: $p"; exit 1; }; done; \
    test -f /usr/share/games/doom/freedoom1.wad && test -f /usr/share/games/doom/freedoom2.wad
# Or an icon.
RUN for i in $(sed -nE 's/^(prog|menu) "[^"]*" ([^ ]+).*/\2/p' /etc/icewm/menu /etc/icewm/toolbar; sed 's/.*: //' /etc/icewm/winoptions); do \
      find /usr/share/icewm/icons /usr/share/icons /usr/share/pixmaps -name "${i}_16x16.*" -o -name "$i.png" | grep -q . \
        || { echo "no icon: $i"; exit 1; }; done
# Nor may a program need something from OpenGL that the stand-in lacks.
RUN for p in xfe xfw xfi dillo Xorg; do \
      ldd "$(command -v $p || echo /usr/libexec/$p)" 2>&1 | grep -iE "error|not found" && exit 1; done; true
