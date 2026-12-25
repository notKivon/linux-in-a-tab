# Sources

The disk image and kernel contain the software below. The latest
[release](https://github.com/notKivon/linux-in-a-tab/releases/latest) has the exact source code of everything under a
GPL, LGPL or MPL licence, with Alpine's patches and build recipes.

- Linux 6.18.71, GPL-2.0. Settings: `guest/kernel/kernel.config`.
- [doomgeneric](https://github.com/ozkl/doomgeneric/tree/e257a09527062bfb986b6e5e0780839b6cbd5b71), GPL-2.0. Changes: `guest/image/files/games/doom.patch` and `doom-x11.c`.
- NetHack, from Alpine's recipe. Changes: `guest/image/files/nethack.sh`.
- IceWM, from Alpine's recipe. Changes: `guest/image/files/icewm.sh` and `menu-scroll.patch`.
- [Peanut-GB](https://github.com/deltabeard/Peanut-GB/tree/d0bcca771c83a2638c93a9ae61f3d51f226dc905) and its MiniGB APU, MIT.
- Game Boy games:
  [Libbet and the Magic Floor](https://github.com/pinobatch/libbet) by Damian Yerrick, Zlib;
  [PostBot](https://github.com/MasterIV/PostBot) by Tobias Rojahn, MIT;
  [Renegade Rush](https://github.com/QuinnPainter/Renegade-Rush) by quinnp, MIT;
  [Tobu Tobu Girl](https://github.com/SimonLarsen/tobutobugirl) by Tangram Games, code MIT, art and music CC BY 4.0.
- Alpine Linux 3.25 packages:

| Package | Version | Licence | Alpine |
|---|---|---|---|
| alpine-base | 3.25.1-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/23591324c1a3658d08c79dbf8ddda4dec89627a4) |
| alpine-baselayout | 3.8.0-r0 | GPL-2.0-only | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/5b1304f9d08f9bd7f8780f7d0cf47f99518b6a65) |
| alpine-keys | 2.6-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b9f23becced4d7b3ccc0fa0f28530243ccd314a0) |
| alsa-lib | 1.2.16.1-r0 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/3d335f311df5b6b841bc6871fa1620dfad6f8a3c) |
| apk-tools | 3.0.12-r0 | GPL-2.0-only | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/74d7fe0883904788d06129b5afcdb6fc6e7a33ea) |
| bash | 5.3.9-r2 | GPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/052899da729dfcd14a202ddd63e5d5cc5e2fb533) |
| brogue | 1.15.1-r0 | AGPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/463d6594e400057875c0524117bf280f48b17d47) |
| brotli | 1.2.1-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/e3aa9d35acbcb4c1f595629ed44299f586ccca59) |
| bubblewrap | 0.13.1-r1 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/75c62e8e6405b6664f220b895cedd6372f69f022) |
| busybox | 1.38.0-r9 | GPL-2.0-only | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/670c4c332e98ff2e88db95867c088c82161d1cf5) |
| bzip2 | 1.0.8-r6 | bzip2-1.0.6 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/33283848034c9885d984c8e8697c645c57324938) |
| c-ares | 1.34.9-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/863067b6a03960f8a8c52f4b8f668f71601ea706) |
| ca-certificates | 20261020-r0 | MPL-2.0 AND MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/1c5642bff0a86736a8ae3a78f13977867add64ff) |
| cairo | 1.18.4-r1 | LGPL-2.1-or-later OR MPL-1.1 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/e54632f6ef658146c2393a8cbd0368a3707d4991) |
| curl | 8.24.0-r0 | curl | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/12256f18f979810fd867a920ef3c2b3262c0f15f) |
| dav1d | 1.5.5-r0 | BSD-2-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/2604fde2df148faff08a7c5a9f546ae15a55d54b) |
| dillo | 3.3.0-r3 | GPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/174f31387e72dfe940d23f1127d0e08163909338) |
| encodings | 1.1.0-r0 | Public Domain | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/c690d2215724c06db60faa7a7de4b8f0d2720682) |
| eudev | 3.2.15-r1 | GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/0a6c89a0bf3ff60d301007f1ad7366d985da3283) |
| expat | 2.11.0-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/17a850105cb64f89503b8f0735b3330a65830387) |
| fastfetch | 2.72.0-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/91e280a0236f1f1959edc87c1bb860a649ea7d4c) |
| flac | 1.5.0-r0 | BSD-3-Clause AND GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b96181e1c32041ce0f98aeee1cf3986334ec64f0) |
| fltk | 1.3.11-r1 | LGPL-2.0-only WITH FLTK-exception | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/7a02ccbc115c031eddb5836df5ed9bf41fb3bd8a) |
| font-adobe-100dpi | 1.0.4-r2 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/49eaddc4f7264d97ca4565c5075752b10b3a9dcb) |
| font-alias | 1.0.6-r0 | custom | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/fb03d82ca5c516e6d8b6a59e2888a47dfaacd6fa) |
| font-cursor-misc | 1.0.4-r1 | Public Domain | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b24a4cdf2a2e4b41de4d78979aa9aae0d1383ebc) |
| font-dejavu | 2.37-r6 | Bitstream-Vera | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/59420f440b2e664f7be1a6e135a3175aab56cd51) |
| font-misc-misc | 1.1.3-r1 | Public Domain | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b24a4cdf2a2e4b41de4d78979aa9aae0d1383ebc) |
| font-terminus | 4.49.1-r4 | OFL-1.1 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/abec7d40d0a7660e575f18f6625e6d74f742ecf0) |
| fontconfig | 2.18.4-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/44b9d3248e6c0afca9fdf2457b272774e970fb4f) |
| fox | 1.6.59-r0 | LGPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b24fb5aaf9ad5b28a3d26902668cc1da1e84b930) |
| freedoom | 0.13.0-r2 | BSD-3-Clause-Clear | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/2e260b4e28b4de6586de4bdfa193ce31cdc6f491) |
| freetype | 2.14.3-r0 | FTL OR GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/ad16b0afc1a315c4095a75ff72ebbe3cfa29b671) |
| fribidi | 1.0.18-r1 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/75c62e8e6405b6664f220b895cedd6372f69f022) |
| gcc | 15.2.0-r9 | GPL-2.0-or-later AND LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/21530a8b7b00b34c648a6b3744d461f32203a885) |
| gdk-pixbuf | 2.44.8-r0 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/2fdebdd2a35d5525c8f3242ead2a57432ea79ae6) |
| gettext | 1.0-r0 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/a0b12dbf67fb047e79a1b76c6dfe6f2904d0d391) |
| giflib | 6.1.3-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/1219878317974e694520f328b3ccdbb38c59433c) |
| glib | 2.90.2-r0 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/fa4232ca1f91623a9a0ddc8c22818f2b38c5895d) |
| glycin | 2.2.6-r0 | MPL-2.0 OR LGPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/2e4366ced7882ca3505395a742d0835308c9a33e) |
| gmp | 6.3.0-r4 | LGPL-3.0-or-later OR GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/206e7b39f7884d62a174aba4d33a42454518c1c2) |
| gnuchess | 6.3.0-r0 | GPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/8968d2a7672e652b19b51ce51fc0b0f21768793b) |
| graphite2 | 1.3.15-r0 | LGPL-2.1-or-later OR MPL-1.1 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/13d7ebc2bf207f3915898a3c1e70cc716f491bd3) |
| harfbuzz | 15.1.0-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/ca4d252888975e4719c2fb137d54af377062d39c) |
| htop | 3.5.3-r0 | GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/1990f80f3b7256ab7b2d0d3fe262dc6b75f5846b) |
| hwdata | 0.413-r0 | GPL-2.0-or-later OR XFree86-1.1 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/692e7966b8e51ffc9d046f09fdf347c5e3e4c2e1) |
| icewm | 4.1.0-r0 | LGPL-2.0-only | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/3602c66b564abe9f74be2aad6191c9dfa50609e4) |
| imlib2 | 1.12.6-r0 | Imlib2 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/50183fc06d924dc1652d771ec113b2c4e53c30a9) |
| lame | 3.100-r5 | LGPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/ffd76e0bae9921b604c4d3fab6e236e6c7b4039a) |
| less | 710-r0 | GPL-3.0-or-later OR BSD-2-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/d1f50baf95a5f577fe6d7a92b6d8f76825461f13) |
| libao | 1.2.2-r5 | GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/5ca2960820110ae129de11a4212a4be031ca1149) |
| libbsd | 0.12.2-r0 | BSD-3-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/02365e78d654a7beb23fd35d7d69f4a649009ede) |
| libcap | 2.78-r1 | BSD-3-Clause OR GPL-2.0-only | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/7daca2f1f7480ef116712b7763095bc5b2937838) |
| libde265 | 1.1.3-r0 | LGPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/8876bc70184820436bf1ce1e1464699412e97b2c) |
| libdrm | 2.4.134-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/2015800769b781bef45917b668d10bffe2ac538f) |
| libeconf | 0.8.8-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/5eca3b0c3affd6256661bd6c5e1ba83e705b4f9a) |
| libepoxy | 1.5.10-r1 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6bd45b53fb316dc01bda59f5feaf1e127eb64f22) |
| libevdev | 1.13.6-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/2af4dd0082956420a61fe680bb3da04034e67e34) |
| libffi | 3.8.3-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/d99c3fd8c7f7a57b42ca1d1dca5638879aac924c) |
| libfontenc | 1.1.10-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/e31467a19198e88cb5c608f3057992ccba8ca49d) |
| libglycin | 2.2.6-r0 | MPL-2.0 OR LGPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/e082abc628fa52571b4d07d09c92435697b119fa) |
| libheif | 1.23.7-r0 | LGPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/39aa05784f536c3c6aff6a43f5415ce7fdac897a) |
| libice | 1.1.2-r0 | X11 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/d4941e833167c30aa1172e6d8420d084698254ab) |
| libid3tag | 0.16.4-r0 | GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/577dff4114f42a67d5a5bb7ddc543d079e6ad544) |
| libidn2 | 2.3.8-r0 | GPL-2.0-or-later OR LGPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/8240e09aa2fdd8f9979b2016be082273965aff0c) |
| libjpeg-turbo | 3.1.3-r0 | BSD-3-Clause AND IJG AND Zlib | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/5fe6bebf850fc964a8525c81548397c39cb6f7cd) |
| libmd | 1.3.0-r0 | BSD-3-Clause AND BSD-2-Clause AND ISC AND Beerware AND Public Domain | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b9f624c71024df38a4cd84bc84b51fc3498f15a7) |
| libogg | 1.3.6-r0 | BSD-3-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/c17e8cd839de47006a648ae64294616569946b3f) |
| libpciaccess | 0.19-r0 | X11 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/d5de88aad8098d25c1b9e53d4ca5e6ff6c90e234) |
| libpng | 1.6.59-r0 | Libpng | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/a25817f5080047111598530e33f3589ff819d840) |
| libpsl | 0.21.5-r3 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6bd45b53fb316dc01bda59f5feaf1e127eb64f22) |
| librsvg | 2.63.4-r0 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/27881e442739d50c01d6cdb91ca8e897d53139ed) |
| libseccomp | 2.6.2-r0 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/1873f25f664d77b27f5fec97e36e735d41821b31) |
| libsm | 1.2.6-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/4eaa957537767ad0344894ad0e609068b26bf85d) |
| libsndfile | 1.2.2-r3 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/52d4cb10a81c427b0162abdc704c2790ea9a0ccd) |
| libunistring | 1.4.2-r0 | GPL-2.0-or-later OR LGPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/30d9f19340385b2cd16eaf1cc6a9a8b30c4afe1c) |
| libvorbis | 1.3.7-r2 | BSD-3-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/fc95c59998285564fbcb0bfb2443898c62e10171) |
| libwebp | 1.6.0-r0 | BSD-3-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/af8b48fabd19b69b00f5efe192f461896a38cf74) |
| libx11 | 1.8.14-r0 | X11 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/92eedfbbb3c66aec3abc0a795e7422412ec5043a) |
| libxau | 1.0.12-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6bd45b53fb316dc01bda59f5feaf1e127eb64f22) |
| libxaw | 1.0.16-r1 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/614e9166706cec427fc3d907b8d981390a42e088) |
| libxcb | 1.17.0-r2 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/5e1b822309fb17cc2ebd46d6fbacb1763acbcdd1) |
| libxcomposite | 0.4.7-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/c0827d5370257f42994fa6711c985015efdf9037) |
| libxcursor | 1.2.3-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/1d6d12ed6f5cc1fc2e382d0bdc6fc90712745e8a) |
| libxcvt | 0.1.3-r0 | custom | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6bd45b53fb316dc01bda59f5feaf1e127eb64f22) |
| libxdamage | 1.1.7-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/5ef54777a8564f6c7515d1e0b04883cbd11ffa32) |
| libxdmcp | 1.1.5-r1 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/614e9166706cec427fc3d907b8d981390a42e088) |
| libxext | 1.3.7-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/4ec252fa3e6e8edf16d0d6da3fe6dd39e2263942) |
| libxfixes | 6.0.2-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/9d33b3af389f39ad78c80e3274aaf5adbbdb8150) |
| libxfont2 | 2.0.10-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/cb2d3c50ea20fe5fbe70378287d22833664bb878) |
| libxft | 2.3.9-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/9a4062b0f278b43370faa58195206c5ef94e7899) |
| libxi | 1.8.4-r0 | MIT AND X11 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/d1aad58f7070b562ae58f7df80a138e516b80e9b) |
| libxinerama | 1.1.6-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/4b83e9a57e623461c4173c3cf261045b7f225b44) |
| libxkbfile | 1.2.0-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/4caf66685895cb1db7bfdfc9f63c1dbf726712fd) |
| libxml2 | 2.13.9-r5 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/28cefc597a1524f6bfd57ad73c234ce901f09834) |
| libxmu | 1.3.1-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6975763371783f76ea45b6a55d224ca72b73d090) |
| libxpm | 3.5.20-r0 | X11 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/72a2f924b8c8c94c90f854fe27fa7d862a078a22) |
| libxrandr | 1.5.5-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/4a608248a9e09710a60f3d9027f19a14a5971dac) |
| libxrender | 0.9.13-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/80072b594f69b9189b151e5f5f5b86a1fb66f708) |
| libxres | 1.2.3-r0 | custom | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/ec786ae36b6704318eea7dad9ad05286cb0e9aca) |
| libxshmfence | 1.3.3-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/8bac74716d06c84627ab02d101fd9d2bafd0a34c) |
| libxt | 1.3.1-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/60222ebeadec75e483e49194130c6963d0fcbf75) |
| lsof | 4.99.7-r0 | custom | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/4fd324540e575bb9532ec93c4e6cc0b570c55491) |
| lua5.4 | 5.4.9-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/afbfdee5c8d567b6d0fc35dc66573ab579f413fb) |
| mkfontscale | 1.2.4-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/e4301c788920ece9e1cd96dfa9d0ea6e7875e755) |
| mpdecimal | 4.0.1-r0 | BSD-2-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/c0519b85456e9b838e3142e1d233aab0b433b476) |
| mpg123 | 1.33.7-r0 | LGPL-2.1-only | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/a4df9227a8dc3521460bdfeea72c1c34a588795a) |
| mtdev | 1.1.7-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6867e384dbfbd0b8efadbca989e9778190e89496) |
| musl | 1.2.6-r7 | MIT, MIT AND BSD-2-Clause AND GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/68e3a21a1aa6cc7d2b493f6dcf2e3489d85bccac) |
| nano | 9.4-r0 | GPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/794c9966b2cf725d3849a7a0f5792c74c1668156) |
| ncurses | 6.6_p20261114-r0 | X11 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/ab3642382454a22a21319ef99ee271d18233b069) |
| nethack | 5.0.0-r0 | NGPL | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/413f3debdbea4020a1ee5509afc191a1639df13b) |
| nettle | 3.10.2-r0 | GPL-2.0-or-later OR LGPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/bf898e6d067c1c0ecc0f5ff39c79fc893399acd8) |
| nghttp2 | 1.71.0-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/f1de02360edd4c640f0661262a930f4cad6c2c2f) |
| openssl | 3.5.10-r0 | Apache-2.0 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/50ad5d792191f346db948d0ca6614c561e3d3b4b) |
| opus | 1.6.1-r0 | BSD-3-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6664b23b1c7a2d0887ff2cb0edc93fccb1474c8b) |
| pango | 1.58.2-r0 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/cffccd8e464575ed5dbf71486eac9fe8ea745585) |
| pax-utils | 1.3.11-r0 | GPL-2.0-only | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b52be3442ea62ff9338745ccac4792fd4c57ab46) |
| pcre2 | 10.49-r0 | BSD-3-Clause | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/da48785f59e5dda94cfe8e5017f13499dbde6e8d) |
| pixman | 0.46.4-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/9337ac809a431f004386ea3e279e3d55f770e7d3) |
| pkgconf | 3.0.11-r0 | ISC | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6de79cdf14142580a42903059dc55f32fcec8ece) |
| python3 | 3.14.11-r0 | PSF-2.0 | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/30e4c1c626052d2b05c8db4e5f6b56cb00a5bcd3) |
| readline | 8.3.3-r1 | GPL-3.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/a854c03acdac188901fb012f7acbee70a36e8041) |
| sdl2-compat | 2.32.74-r0 | Zlib | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/0b88fb6248839d4c24fc43233dc647a7063d1fe1) |
| sdl2_image | 2.8.12-r0 | Zlib | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/56f62083910478e306efe0f2d1125c4856951e18) |
| sdl3 | 3.4.20-r0 | Zlib | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/1744fe8cc40d2baca9292598f37e4e88f87afdd4) |
| shared-mime-info | 2.4-r7 | GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/74df86bcbb3a36bdffe8a4738fadbd44ede405bc) |
| sqlite | 3.54.1-r1 | blessing | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/ddb607fc6a9760030870a64faf14e207f5aa8b4c) |
| tcc | 0.9.27_git20260714-r1 | LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/7d28fa03ec6ea53097d6035da0db66a9a9015b31) |
| tiff | 4.7.2-r0 | libtiff | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/3d43d2988fa7c8f32ad9fc8974eef6688aac04de) |
| util-linux | 2.42.4-r3 | BSD-3-Clause, LGPL-2.1-or-later, Public-Domain | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/087ea48145e24307010ba91f403c5ff8f402568c) |
| util-macros | 1.20.2-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/ff5bcaba738490af891f11024ced8940d8f9eeb4) |
| wget | 1.25.0-r3 | GPL-3.0-or-later WITH OpenSSL-Exception | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/7a02ccbc115c031eddb5836df5ed9bf41fb3bd8a) |
| xauth | 1.1.5-r0 | custom | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/f26dc74fee419e8a1d85d27df6bd760540dd8329) |
| xcalc | 1.1.3-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/81a804e0ad2cc96aa4684c4cbf82c1e44bcf9e90) |
| xcb-util | 0.4.1-r3 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/33283848034c9885d984c8e8697c645c57324938) |
| xclock | 1.2.1-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/c43328db08173198cb968e227542ae20281d193f) |
| xeyes | 1.3.1-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/30c1e6d4b7e637ea2de362e08346cc2fdd243bed) |
| xf86-input-evdev | 2.11.0-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/9d249c5f6dfc6798e1126d28f903234289f219a7) |
| xf86-video-fbdev | 0.5.0-r6 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/614e9166706cec427fc3d907b8d981390a42e088) |
| xfe | 2.1.7-r0 | GPL-2.0-only | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/e693a3834a27ed7d1cfac9a1ed78b0f7961db12c) |
| xinit | 1.4.4-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/047b564ce73b62cc996735eae70c03591b3d792a) |
| xkbcomp | 1.5.0-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/aa8ee026b4c1ab3a33ac7feeba3bbdd2ee151ea6) |
| xkeyboard-config | 2.49-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b42417bc5452295d45815808561d1f2a61eb5064) |
| xmodmap | 1.0.11-r1 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/1c8874eacceeaf02712129a30a1bbdab7be04528) |
| xorg-server | 21.1.26-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/bdb951c0362ec1237c31990a4226cde51dde809c) |
| xrdb | 1.2.2-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/6867e384dbfbd0b8efadbca989e9778190e89496) |
| xset | 1.2.5-r1 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/e1b77cbba8275696e70cc7c1c4c8d25961f84393) |
| xsetroot | 1.1.3-r1 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/e1b77cbba8275696e70cc7c1c4c8d25961f84393) |
| xterm | 413-r0 | MIT | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/040715540de4e35758d789c064533e093731c0bc) |
| xz | 5.8.5-r0 | GPL-2.0-or-later AND 0BSD AND Public-Domain AND LGPL-2.1-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/9d880e4d52b41141cc81ecd3e4ad39d7eb607923) |
| zlib | 1.4-r0 | Zlib | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/b2950bb0ed4be3c96c018350a4d1848316bf211c) |
| zstd | 1.6.0-r1 | BSD-3-Clause OR GPL-2.0-or-later | [recipe](https://gitlab.alpinelinux.org/alpine/aports/-/commit/feb6f46f38c5a25cb9b9cebb594733e9edea6be1) |
