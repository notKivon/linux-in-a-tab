#!/usr/bin/env python3
"""Collects the source code of what the disk image and kernel contain.

Writes SOURCES.md, which lists every package, and build/sources/, which holds
the exact sources of those whose licences ask for them. Needs Docker.
"""
import collections, concurrent.futures, hashlib, io, pathlib, re, subprocess, tarfile, tempfile, time

root = pathlib.Path(__file__).resolve().parent.parent
out = root / "build/sources"
out.mkdir(parents=True, exist_ok=True)
docker_file = (root / "guest/image/Dockerfile").read_text()
alpine = re.search(r"FROM alpine:(\S+)", docker_file)[1]
doom = re.search(r"git checkout -q (\w+)", docker_file)[1]
peanut = re.search(r"commit=(\w+)", docker_file)[1]
nethack = re.search(r"raw/(\w{40})", (root / "guest/image/files/nethack.sh").read_text())[1]
icewm = re.search(r"raw/(\w{40})", (root / "guest/image/files/icewm.sh").read_text())[1]
kernel = re.search(r"VERSION=(\S+)", (root / "guest/kernel/build.sh").read_text())[1]
APORTS = "https://gitlab.alpinelinux.org/alpine/aports/-"


def get(url):
    """Downloads a file, or returns None if it does not exist."""
    # Not urllib: Python on macOS often has no certificates to check HTTPS with.
    for attempt in range(4):
        with tempfile.NamedTemporaryFile() as file:
            status = subprocess.run(
                ["curl", "-sSL", "--max-time", "600", "-o", file.name, "-w", "%{http_code}", url],
                capture_output=True, text=True).stdout
            if status == "200":
                return pathlib.Path(file.name).read_bytes()
        if status == "404":
            return None
        time.sleep(2 ** attempt)
    raise RuntimeError(f"cannot download {url}")


database = subprocess.run(
    ["docker", "run", "--rm", "--platform", "linux/riscv64", "linux-emu-desktop",
     "sh", "-c", "cat /lib/apk/db/installed 2>/dev/null || cat /usr/lib/apk/db/installed"],
    capture_output=True, text=True, check=True).stdout
origins = collections.defaultdict(set)
for record in database.strip().split("\n\n"):
    field = dict(l.split(":", 1) for l in reversed(record.split("\n")) if l[1:2] == ":")
    if field["o"] == "no-gl":
        continue  # made here, by guest/image/files/no-gl.sh
    # Rebuilt here from these recipes.
    field["c"] = {"nethack": nethack, "icewm": icewm}.get(field["o"]) or field["c"]
    origins[field["o"], field["V"], field["c"]].add(field["L"])


def collect(item):
    (name, version, commit), licences = item
    if not re.search("GPL|MPL|EPL|CDDL", " ".join(licences)):
        return None
    target = out / f"{name}-{version}.tar"
    if target.exists():
        return None
    for repository in "main", "community":
        archive = get(f"{APORTS}/archive/{commit}/aports.tar.gz?path={repository}/{name}")
        if not archive:
            continue
        recipe = {}
        with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
            for member in tar:
                if member.isfile():
                    recipe[member.name.split(f"{repository}/{name}/", 1)[-1]] = tar.extractfile(member).read()
        if "APKBUILD" in recipe:
            break
    else:
        return f"{name}: no recipe"
    sums = re.search(r'sha512sums="(.*?)"', recipe["APKBUILD"].decode(), re.S)
    for digest, file in re.findall(r"([0-9a-f]{128})\s+(\S+)", sums[1] if sums else ""):
        if file in recipe:
            continue
        data = (get(f"https://distfiles.alpinelinux.org/distfiles/v{alpine}/{file}")
                or get(f"https://distfiles.alpinelinux.org/distfiles/edge/{file}"))
        if data is None:
            return f"{name}: {file} is missing"
        if hashlib.sha512(data).hexdigest() != digest:
            return f"{name}: {file} does not match its checksum"
        recipe[file] = data
    with tarfile.open(target.with_suffix(".part"), "w") as tar:
        for file, data in sorted(recipe.items()):
            info = tarfile.TarInfo(f"{name}-{version}/{file}")
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    target.with_suffix(".part").rename(target)


def other(url, file):
    if not (out / file).exists():
        data = get(url)
        if data is None:
            return f"{file}: missing"
        (out / file).write_bytes(data)


with concurrent.futures.ThreadPoolExecutor(8) as pool:
    jobs = [pool.submit(collect, item) for item in origins.items()]
    jobs.append(pool.submit(other, f"https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-{kernel}.tar.xz",
                            f"linux-{kernel}.tar.xz"))
    jobs.append(pool.submit(other, f"https://github.com/ozkl/doomgeneric/archive/{doom}.tar.gz",
                            f"doomgeneric-{doom[:12]}.tar.gz"))
    problems = [p for p in (job.result() for job in jobs) if p]

rows = [f"| {n} | {v} | {', '.join(sorted(l))} | [recipe]({APORTS}/commit/{c}) |"
        for (n, v, c), l in sorted(origins.items())]
(root / "SOURCES.md").write_text(f"""# Sources

The disk image and kernel contain the software below. The latest
[release](https://github.com/notKivon/linux-in-a-tab/releases/latest) has the exact source code of everything under a
GPL, LGPL or MPL licence, with Alpine's patches and build recipes.

- Linux {kernel}, GPL-2.0. Settings: `guest/kernel/kernel.config`.
- [doomgeneric](https://github.com/ozkl/doomgeneric/tree/{doom}), GPL-2.0. Changes: `guest/image/files/games/doom.patch` and `doom-x11.c`.
- NetHack, from Alpine's recipe. Changes: `guest/image/files/nethack.sh`.
- IceWM, from Alpine's recipe. Changes: `guest/image/files/icewm.sh` and `menu-scroll.patch`.
- [Peanut-GB](https://github.com/deltabeard/Peanut-GB/tree/{peanut}) and its MiniGB APU, MIT.
- Game Boy games:
  [Libbet and the Magic Floor](https://github.com/pinobatch/libbet) by Damian Yerrick, Zlib;
  [PostBot](https://github.com/MasterIV/PostBot) by Tobias Rojahn, MIT;
  [Renegade Rush](https://github.com/QuinnPainter/Renegade-Rush) by quinnp, MIT;
  [Tobu Tobu Girl](https://github.com/SimonLarsen/tobutobugirl) by Tangram Games, code MIT, art and music CC BY 4.0.
- Alpine Linux {alpine} packages:

| Package | Version | Licence | Alpine |
|---|---|---|---|
""" + "\n".join(rows) + "\n")
print("\n".join(problems) or "no problems")
