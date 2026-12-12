#!/usr/bin/env bash
# fixtures.sh WORK_DIR: the shared, deterministic test data every app's workload uses
# (WORK_DIR/fixtures, ~5 MB). Copies small subsets of the frozen Rust and Linux trees (never
# modifies them); everything else is generated with fixed seeds and fixed timestamps; git
# history uses fixed author/committer names and dates. Re-running replaces WORK_DIR/fixtures.
# Needs: bash, coreutils, git, python3.  See REVIEW.md ("Fixtures") for what each path is for.
set -euo pipefail
WORK=${1:?usage: fixtures.sh WORK_DIR}
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
DATA=${VORTEX_DATA:-$(cd "$HERE/../../data" && pwd)}
R=$DATA/rust_walk_b5655abaf31     # read-only
L=$DATA/linux_walk_v6.6           # read-only
mkdir -p "$WORK"; WORK=$(cd "$WORK" && pwd)
F=$WORK/fixtures
rm -rf "$F"; mkdir -p "$F"
export LC_ALL=C TZ=UTC GIT_CONFIG_NOSYSTEM=1 HOME=$F/.githome
# fixed identity and date for every git operation (commits override the date; reflogs use it)
export GIT_AUTHOR_NAME="Vortex Workload" GIT_AUTHOR_EMAIL=vortex@example.com GIT_COMMITTER_NAME="Vortex Workload" \
       GIT_COMMITTER_EMAIL=vortex@example.com GIT_COMMITTER_DATE="2024-01-09T10:00:00+00:00"
mkdir -p "$HOME"; printf '[init]\n\tdefaultBranch = main\n' >"$HOME/.gitconfig"

# copy SRC... into DIR (regular files only, no symlinks followed outside)
cpin() { local d=$1; shift; mkdir -p "$d"; cp -r --no-preserve=all "$@" "$d/"; }

# ---- generated data (csv, json, firmware.bin, demo.cast, bash_history) ----
python3 -I "$HERE/common/gen_fixtures.py" "$F"

# ---- tree/: the directory tree, a git repo (Rust + C + Python + docs) ----
T=$F/tree
mkdir -p "$T"
cpin "$T/rust" "$R/library/core/src/iter" "$R/library/core/src/slice" "$R/library/core/src/str"
cp -r --no-preserve=all "$R/compiler/rustc_data_structures/src" "$T/rust/data_structures"
cpin "$T/linux/lib" "$L"/lib/{sort.c,list_sort.c,string.c,bsearch.c,rbtree.c,kstrtox.c}
cpin "$T/linux/include/linux" "$L"/include/linux/{list.h,sort.h,rbtree.h,kstrtox.h}
cpin "$T/python" "$L"/scripts/{checkkconfigsymbols.py,spdxcheck.py,bpf_doc.py} \
                 "$R"/src/etc/{lldb_providers.py,gdb_providers.py}
cpin "$T/docs" "$R"/src/doc/rustc/src/{what-is-rustc.md,command-line-arguments.md,exploit-mitigations.md}
cp "$L/Documentation/process/2.Process.rst" "$T/docs/process.txt"
cp "$L/CREDITS" "$T/docs/CREDITS.txt"
cat >"$T/README.md" <<'EOF'
# vortex fixture tree

Small subsets of the Rust (b5655abaf31) and Linux (v6.6) sources, used as the
directory tree for the tldr workloads.

- `rust/`: `core::iter`, `core::slice` (incl. `slice::sort`), `core::str`, `rustc_data_structures`
- `linux/`: `lib/sort.c` and friends, a few headers
- `python/`: scripts from both trees
- `docs/`: rustc book chapters, `process.txt`, `CREDITS.txt`
EOF
printf 'build/\n*.log\n.cache/\n' >"$T/.gitignore"
G() { git -C "$T" "$@"; }
commit() { # commit DATE MESSAGE PATHS...
  local d=$1 m=$2; shift 2
  G add -- "$@"
  GIT_AUTHOR_NAME="Vortex Workload" GIT_AUTHOR_EMAIL=vortex@example.com \
  GIT_COMMITTER_NAME="Vortex Workload" GIT_COMMITTER_EMAIL=vortex@example.com \
  GIT_AUTHOR_DATE="$d" GIT_COMMITTER_DATE="$d" G commit -q -m "$m"
}
tag() { GIT_COMMITTER_NAME="Vortex Workload" GIT_COMMITTER_EMAIL=vortex@example.com \
        GIT_COMMITTER_DATE="$2" G tag -a -m "release $1" "$1"; }
G init -q -b main
commit "2024-01-01T10:00:00+00:00" "feat: add iterator sources" README.md .gitignore rust/iter
tag v0.1.0 "2024-01-01T10:00:00+00:00"
G checkout -q -b feature
printf 'notes for the feature branch\nsort order: stable\n' >"$T/notes.txt"
commit "2024-01-02T10:00:00+00:00" "feat(notes): add feature notes" notes.txt
printf 'notes for the feature branch\nsort order: unstable\n' >"$T/notes.txt"
commit "2024-01-03T10:00:00+00:00" "fix(notes): correct sort order" notes.txt
G checkout -q main
commit "2024-01-04T10:00:00+00:00" "feat: add slice sources" rust/slice
commit "2024-01-05T10:00:00+00:00" "fix: add linux sort helpers" linux
commit "2024-01-06T10:00:00+00:00" "docs: add rustc documentation" docs
tag v0.2.0 "2024-01-06T10:00:00+00:00"
commit "2024-01-07T10:00:00+00:00" "refactor: add str and data structures" rust/str rust/data_structures
commit "2024-01-08T10:00:00+00:00" "chore: add python scripts" python
# working-copy state: one modified, one untracked, ignored and hidden files
printf '\nWork in progress: sort benchmarks.\n' >>"$T/README.md"
printf 'scratch: sort() experiments\n' >"$T/scratch.txt"
mkdir -p "$T/build" "$T/.hidden"
printf 'ignored build output: sort ok\n' >"$T/build/output.txt"
printf 'debug: sort called 3 times\n' >"$T/debug.log"
printf 'hidden config: sort=stable\n' >"$T/.hidden/config.txt"

# ---- diff/: an old and a new version of one Rust file (delta) ----
mkdir -p "$F/diff"
cp "$R/library/core/src/slice/sort/select.rs" "$F/diff/old.rs"
sed -e 's/partition_at_index/partition_at_idx/g' -e '30,36d' \
    -e '60a\    // vortex: an inserted comment line' -e 's/^\(\s*\)debug_assert!/\1assert!/' \
    "$F/diff/old.rs" >"$F/diff/new.rs"

# ---- c_project/: small C project with a Makefile (hyperfine, bear, sccache) ----
C=$F/c_project; mkdir -p "$C"
cat >"$C/main.c" <<'EOF'
/* self-contained: `gcc main.c` links on its own */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int cmp_int(const void *a, const void *b) {
    int x = *(const int *)a, y = *(const int *)b;
    return (x > y) - (x < y);
}

int main(int argc, char **argv) {
    int n = argc > 1 ? atoi(argv[1]) : 1000;
    int *v = malloc(sizeof(int) * (size_t)n);
    unsigned s = 12345;
    for (int i = 0; i < n; i++) { s = s * 1103515245u + 12345u; v[i] = (int)(s >> 8) % 10000; }
    qsort(v, (size_t)n, sizeof(int), cmp_int);
    printf("min=%d max=%d median=%d\n", v[0], v[n - 1], v[n / 2]);
    free(v);
    return 0;
}
EOF
cat >"$C/util.h" <<'EOF'
#ifndef UTIL_H
#define UTIL_H
#include <stddef.h>
size_t util_count_words(const char *s);
void util_reverse(char *s);
unsigned util_hash(const char *s);
#endif
EOF
cat >"$C/util.c" <<'EOF'
#include <ctype.h>
#include <string.h>
#include "util.h"
size_t util_count_words(const char *s) {
    size_t n = 0; int in = 0;
    for (; *s; s++) { if (isspace((unsigned char)*s)) in = 0; else if (!in) { in = 1; n++; } }
    return n;
}
void util_reverse(char *s) {
    size_t n = strlen(s);
    for (size_t i = 0; i < n / 2; i++) { char t = s[i]; s[i] = s[n - 1 - i]; s[n - 1 - i] = t; }
}
unsigned util_hash(const char *s) { unsigned h = 5381; while (*s) h = h * 33 + (unsigned char)*s++; return h; }
EOF
cat >"$C/words.c" <<'EOF'
#include <stdio.h>
#include "util.h"
int main(void) {
    char buf[] = "the quick brown fox";
    printf("%zu words, hash %u\n", util_count_words(buf), util_hash(buf));
    util_reverse(buf);
    printf("%s\n", buf);
    return 0;
}
EOF
cat >"$C/Makefile" <<'EOF'
# targets: all (default), target1 (sorter), target2 (words + libutil.a), clean
CC ?= cc
CFLAGS ?= -O2 -Wall
all: target1 target2
target1: sorter
target2: words
sorter: main.o
	$(CC) $(CFLAGS) -o $@ $^
words: words.o libutil.a
	$(CC) $(CFLAGS) -o $@ words.o -L. -lutil
libutil.a: util.o
	ar rcs $@ $^
%.o: %.c util.h
	$(CC) $(CFLAGS) -c -o $@ $<
clean:
	rm -f *.o *.a sorter words
.PHONY: all target1 target2 clean
EOF

# ---- py_project/: small Python project (uv, ruff, py-spy) ----
P=$F/py_project; mkdir -p "$P/src/vortex_demo"
cat >"$P/pyproject.toml" <<'EOF'
[project]
name = "vortex-demo"
version = "0.1.0"
description = "Fixture project for the vortex workloads"
readme = "README.md"
requires-python = ">=3.9"
dependencies = []

[build-system]
requires = ["uv_build==0.9.30"]
build-backend = "uv_build"
EOF
printf '# vortex-demo\n\nFixture Python project.\n' >"$P/README.md"
cat >"$P/src/vortex_demo/__init__.py" <<'EOF'
"""Fixture package: a few small, deterministic functions."""
import os, sys
from collections import Counter


def word_counts(text):
    return Counter(w.lower() for w in text.split())


def fib(n):
    return n if n < 2 else fib(n - 1) + fib(n - 2)
EOF
cp --no-preserve=all "$L/scripts/spdxcheck.py" "$L/scripts/checkkconfigsymbols.py" "$P/src/vortex_demo/"
cat >"$P/busy.py" <<'EOF'
"""CPU-bound workload for profilers: busy.py [SECONDS] (default 2; 0 = forever).
Allows any process to ptrace it (PR_SET_PTRACER_ANY), so py-spy works without root
under kernel.yama.ptrace_scope=1."""
import ctypes, sys, time

try:
    ctypes.CDLL(None).prctl(0x59616d61, ctypes.c_ulong(-1 & 0xFFFFFFFFFFFFFFFF), 0, 0, 0)
except Exception:
    pass


def fib(n):
    return n if n < 2 else fib(n - 1) + fib(n - 2)


def primes(limit):
    sieve = bytearray([1]) * limit
    for i in range(2, int(limit ** 0.5) + 1):
        if sieve[i]:
            sieve[i * i::i] = bytearray(len(sieve[i * i::i]))
    return sum(sieve) - 2


def shuffle_sort(n, seed=7):
    xs, s = [], seed
    for _ in range(n):
        s = (s * 1103515245 + 12345) % 2 ** 31
        xs.append(s)
    return sorted(xs)[n // 2]


def work():
    return fib(18) + primes(20000) + shuffle_sort(5000)


def main():
    seconds = float(sys.argv[1]) if len(sys.argv) > 1 else 2.0
    end = time.monotonic() + seconds
    rounds = 0
    while seconds == 0 or time.monotonic() < end:
        work()
        rounds += 1
    print("rounds", rounds if seconds else "inf")


if __name__ == "__main__":
    main()
EOF

# ---- rust_project/: tiny Cargo project without dependencies (rustup run ... cargo build) ----
mkdir -p "$F/rust_project/src"
cat >"$F/rust_project/Cargo.toml" <<'EOF'
[package]
name = "vortex_hello"
version = "0.1.0"
edition = "2021"

[dependencies]
EOF
cat >"$F/rust_project/src/main.rs" <<'EOF'
trait Shape { fn area(&self) -> f64; }
struct Sq(f64);
struct Circle(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 * self.0 } }
impl Shape for Circle { fn area(&self) -> f64 { 3.14159 * self.0 * self.0 } }
fn main() {
    let shapes: Vec<Box<dyn Shape>> = vec![Box::new(Sq(2.0)), Box::new(Circle(1.0))];
    let total: f64 = shapes.iter().map(|s| s.area()).sum();
    println!("total area {total:.2}");
}
EOF

# ---- book/: mdbook skeleton (rustc book chapters) ----
B=$F/book; mkdir -p "$B/src"
cat >"$B/book.toml" <<'EOF'
[book]
title = "Vortex Fixture Book"
authors = ["Vortex Workload"]
language = "en"
src = "src"
EOF
cp "$R/src/doc/rustc/src/what-is-rustc.md" "$B/src/chapter_1.md"
cp "$R/src/doc/rustc/src/command-line-arguments.md" "$B/src/chapter_2.md"
cp "$R/src/doc/rustc/src/exploit-mitigations.md" "$B/src/chapter_3.md"
chmod u+w "$B"/src/*.md
cat >"$B/src/SUMMARY.md" <<'EOF'
# Summary

[Introduction](README.md)

- [What is rustc?](chapter_1.md)
- [Command-line arguments](chapter_2.md)
- [Exploit mitigations](chapter_3.md)
EOF
printf '# Vortex Fixture Book\n\nChapters copied from the rustc book.\n' >"$B/src/README.md"

# ---- nu/script.nu ----
mkdir -p "$F/nu"
cat >"$F/nu/script.nu" <<'EOF'
# fixture nushell script: tables, files, strings (portable across nu 0.10x-0.11x)
let tree = ($env.F | path join tree)
let big = (ls ($tree | path join rust iter adapters) | where type == file | sort-by size | reverse | first 5)
print ($big | select name size)
let people = (open ($env.F | path join csv people.csv))
print ($people | group-by city | transpose city rows | each {|r| {city: $r.city, n: ($r.rows | length)} } | sort-by n --reverse | first 5)
print ($people | get age | math avg)
print (open ($env.F | path join json data.json) | get cities | where population > 1000000 | get name)
print ("nu is executed" | str upcase | str length)
EOF

# ---- www/ + server/: docroot and the local HTTP server (hurl, asciinema play URL, rustscan) ----
mkdir -p "$F/www" "$F/server"
cp "$HERE/common/http_server.py" "$F/server/"
cp "$F/json/data.json" "$F/csv/people.csv" "$F/cast/demo.cast" "$F/www/"
printf '<!doctype html>\n<html><head><title>vortex</title></head><body><h1>vortex fixture</h1><p>ok</p></body></html>\n' >"$F/www/index.html"

# ---- deterministic mtimes (eza/lsd sort by time): base + 1 min per path, sorted ----
rm -rf "$HOME"
base=1704067200 i=0
while IFS= read -r p; do
  touch -h -d "@$((base + i * 60))" "$p"; i=$((i + 1))
done < <(find "$F" | sort)
git -C "$T" update-index -q --refresh >/dev/null || true
touch -h -d "@$base" "$T/.git" "$T/.git/index"   # rewritten by the refresh (its content has inode/ctime data)
echo "fixtures in $F ($(du -sh "$F" | cut -f1))"
