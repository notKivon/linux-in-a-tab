#!/bin/sh
# Rebuilds Alpine's NetHack package. Theirs (5.0.0-r0) stops as soon as a game
# starts: it was built with Lua 5.4.9 but accepts only 5.4.8.
set -eu
recipe=https://gitlab.alpinelinux.org/alpine/aports/-/raw/413f3debdbea4020a1ee5509afc191a1639df13b/community/nethack
adduser -D builder && addgroup builder abuild
mkdir /nethack && cd /nethack
curl -sSfL --retry 5 --retry-all-errors --remote-name-all $recipe/APKBUILD $recipe/systemlua.patch
sha256sum -c <<'SUMS'
9691a62b046be89bacd79890ad7329d9c622aebff1e737595a927fd3efe62e7b  APKBUILD
d156700e131d0677ac275afdf308925a0daf8bc71f9cd77cc0f50c362eebe41b  systemlua.patch
SUMS
# Take whichever version it is built with.
sed -i 's|^	default_prepare$|&\n	sed -i "s/EXPECTED 50408/EXPECTED LUA_VERSION_RELEASE_NUM/" src/nhlua.c|' APKBUILD
grep -q LUA_VERSION_RELEASE_NUM APKBUILD
chown -R builder /nethack
su builder -c 'abuild-keygen -anq'
find /home/builder -name '*.pub' -exec cp {} /etc/apk/keys/ ';'
su builder -c 'abuild -d -P /nethack/out'
cp "$(find /nethack/out -name 'nethack-5*.apk')" /nethack.apk
