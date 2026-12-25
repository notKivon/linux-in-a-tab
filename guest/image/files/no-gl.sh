#!/bin/sh
# Makes a package that stands in for Mesa. The X server and the toolkits link to
# OpenGL without using it here, and Mesa brings 190 MB of libraries with it.
# Usage: no-gl.sh <libraries that use OpenGL>...
set -eu
adduser -D builder && addgroup builder abuild
mkdir -p /stand-in && cd /stand-in
nm -D --undefined-only "$@" | awk '$1 == "U" { print $2 }' | sort -u > needed
symbols() { grep -E "$1" needed | sed 's/.*/void *&(void) { return 0; }/'; }
symbols '^glu' > GLU.c
symbols '^gl([A-Z]|X[A-Z])' | grep -v ' \*glu' > GL.c
echo > EGL.c; echo > gbm.c
cat > APKBUILD <<'P'
pkgname=no-gl
pkgver=1
pkgrel=0
pkgdesc="Stands in for Mesa, without 3D"
url="https://github.com/notKivon/linux-in-a-tab"
arch="all"
license="MIT"
options="!check !strip !tracedeps"
provides="mesa=99 mesa-gl=99 mesa-gles=99 mesa-egl=99 mesa-gbm=99 glu=99
	so:libGL.so.1=1.2.0 so:libGLU.so.1=1.3.1 so:libEGL.so.1=1.0.0 so:libgbm.so.1=1.0.0"
package() {
	mkdir -p "$pkgdir"/usr/lib
	for l in GL GLU EGL gbm; do
		gcc -w -shared -Os -fno-builtin -Wl,-soname,lib$l.so.1 -o "$pkgdir"/usr/lib/lib$l.so.1 "$startdir"/$l.c
	done
}
P
chown -R builder /stand-in
su builder -c 'abuild-keygen -anq'
find /home/builder -name '*.pub' -exec cp {} /etc/apk/keys/ ';'
su builder -c 'abuild -d -P /stand-in/out'
cp "$(find /stand-in/out -name 'no-gl-1*.apk')" /no-gl.apk
wc -l GL.c GLU.c
