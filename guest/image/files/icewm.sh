#!/bin/sh
# Rebuilds Alpine's IceWM package. Theirs moves a menu around the screen when the
# mouse wheel turns, even if all of it is already showing.
set -eu
recipe=https://gitlab.alpinelinux.org/alpine/aports/-/raw/3602c66b564abe9f74be2aad6191c9dfa50609e4/community/icewm
adduser -D builder && addgroup builder abuild
mkdir /icewm && cd /icewm
curl -sSfL --retry 5 --retry-all-errors --remote-name-all $recipe/APKBUILD $recipe/cmake-locale-install.patch $recipe/fix-strtest.patch
echo '0a4511a2f150d200da748874316ecbdfe1a71311d73aa19dd597bc27ee20a0b4  APKBUILD' | sha256sum -c
cp /menu-scroll.patch .
cat >> APKBUILD <<'P'
options="!check"
prepare() {
	default_prepare
	patch -p1 < "$startdir"/menu-scroll.patch
}
P
chown -R builder /icewm
su builder -c 'abuild-keygen -anq'
find /home/builder -name '*.pub' -exec cp {} /etc/apk/keys/ ';'
su builder -c 'abuild -d -P /icewm/out'
cp "$(find /icewm/out -name 'icewm-4*.apk')" /icewm.apk
