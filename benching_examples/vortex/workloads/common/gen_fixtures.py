"""Generated (non-copied) fixtures, deterministic (fixed seed, fixed timestamps).
Usage: python3 -I gen_fixtures.py FIXTURES_DIR
Writes: csv/people.csv, csv/cities.csv, json/data.json, bin/firmware.bin, cast/demo.cast,
history/bash_history."""
import csv, gzip, io, json, os, random, struct, sys, tarfile, zipfile, zlib

out = sys.argv[1]
rng = random.Random(20261208)


def path(*p):
    full = os.path.join(out, *p)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    return full


# --- CSV: 200 people, 12 cities (join key: people.city ~ cities.Name, case differs) ---
FIRST = ["Ada", "Alan", "Grace", "Linus", "Barbara", "Ken", "Dennis", "Margaret", "Edsger", "Frances",
         "John", "Radia", "Niklaus", "Tony", "Leslie", "Donald"]
LAST = ["Lovelace", "Turing", "Hopper", "Torvalds", "Liskov", "Thompson", "Ritchie", "Hamilton",
        "Dijkstra", "Allen", "Backus", "Perlman", "Wirth", "Hoare", "Lamport", "Knuth"]
CITIES = [("Paris", "France", 2102650), ("Lima", "Peru", 9751717), ("Oslo", "Norway", 709037),
          ("Kyoto", "Japan", 1463723), ("Nairobi", "Kenya", 4397073), ("Quito", "Ecuador", 2800388),
          ("Zurich", "Switzerland", 421878), ("Dublin", "Ireland", 592713), ("Austin", "USA", 974447),
          ("Pune", "India", 7276000), ("Leeds", "UK", 812000), ("Perth", "Australia", 2141834)]
with open(path("csv", "people.csv"), "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["id", "name", "city", "age", "email", "score"])
    for i in range(1, 201):
        fn, ln = rng.choice(FIRST), rng.choice(LAST)
        city = rng.choice(CITIES)[0].lower() if i % 3 == 0 else rng.choice(CITIES)[0]
        w.writerow([i, f"{fn} {ln}", city, rng.randint(18, 90), f"{fn.lower()}.{ln.lower()}{i}@example.com",
                    f"{rng.uniform(0, 100):.2f}"])
with open(path("csv", "cities.csv"), "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["Name", "Country", "Population"])
    for c in CITIES:
        w.writerow(c)

# --- JSON ---
data = {"name": "vortex-fixtures", "version": "1.0.0", "seed": 20261208,
        "cities": [{"name": n, "country": c, "population": p} for n, c, p in CITIES],
        "matrix": [[rng.randint(0, 9) for _ in range(6)] for _ in range(6)],
        "flags": {"verbose": False, "level": 3, "tags": ["alpha", "beta", "gamma"]}}
with open(path("json", "data.json"), "w") as f:
    json.dump(data, f, indent=2)
    f.write("\n")


# --- firmware-like blob for binwalk: padding + PNG + gzip + zip + tar + padding ---
def png(width=32, height=32):
    raw = b"".join(b"\x00" + bytes(v for x in range(width) for v in ((x * 8) % 256, (y * 8) % 256, ((x ^ y) * 8) % 256))
                   for y in range(height))

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


text = ("".join(f"line {i}: the quick brown fox jumps over the lazy dog\n" for i in range(400))).encode()
gz = io.BytesIO()
with gzip.GzipFile(filename="payload.txt", mode="wb", fileobj=gz, mtime=0) as g:
    g.write(text)
zb = io.BytesIO()
with zipfile.ZipFile(zb, "w", zipfile.ZIP_DEFLATED) as z:
    for name, body in [("etc/config.txt", b"mode=fast\nlevel=3\n" * 20), ("www/index.html", b"<html>hi</html>\n" * 30)]:
        zi = zipfile.ZipInfo(name, date_time=(2024, 1, 1, 0, 0, 0))
        zi.compress_type = zipfile.ZIP_DEFLATED
        z.writestr(zi, body)
tb = io.BytesIO()
with tarfile.open(fileobj=tb, mode="w", format=tarfile.USTAR_FORMAT) as t:
    for name, body in [("bin/init.sh", b"#!/bin/sh\necho boot\n"), ("lib/data.bin", bytes(range(256)) * 8)]:
        ti = tarfile.TarInfo(name)
        ti.size, ti.mtime, ti.mode, ti.uid, ti.gid = len(body), 1704067200, 0o644, 0, 0
        t.addfile(ti, io.BytesIO(body))


def pad(n):
    return bytes(rng.getrandbits(8) for _ in range(n))


blob = pad(512) + png() + b"\x00" * 256 + gz.getvalue() + pad(1024) + zb.getvalue() + b"\xff" * 512 + tb.getvalue() + pad(4096)
with open(path("bin", "firmware.bin"), "wb") as f:
    f.write(blob)

# --- asciicast v2 (short: ~1.5 s of events) ---
with open(path("cast", "demo.cast"), "w") as f:
    f.write(json.dumps({"version": 2, "width": 80, "height": 24, "timestamp": 1704067200,
                        "env": {"SHELL": "/bin/bash", "TERM": "xterm-256color"}}) + "\n")
    t = 0.0
    for line in ["$ ls\r\n", "Cargo.toml  src\r\n", "$ cargo run\r\n", "   Compiling demo v0.1.0\r\n",
                 "Hello, world!\r\n", "$ exit\r\n"]:
        for ch in [line[:len(line) // 2], line[len(line) // 2:]]:
            t += 0.12
            f.write(json.dumps([round(t, 3), "o", ch]) + "\n")

# --- shell history (atuin import auto, mcfly) ---
HIST = ["ls", "ls -la", "cd tree", "rg sort", "git status", "git log --oneline", "make", "make clean",
        "sort -u names.txt", "cat README.md", "cargo build", "cargo test", "python3 busy.py",
        "fd -e rs", "git diff", "ls docs", "grep -r sort linux", "vim notes.txt", "make target1",
        "git commit -m 'fix: typo'"]
with open(path("history", "bash_history"), "w") as f:
    for i in range(120):
        f.write(f"#{1704067200 + i * 37}\n{HIST[(i * 7) % len(HIST)]}\n")
