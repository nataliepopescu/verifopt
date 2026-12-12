# Vortex workloads: review

Workloads for the Vortex-style dynamic-dispatch study: each of the 34 drivable programs of
`../candidates.tsv` runs every example of its tldr page (tldr-pages commit be92b292,
`pages/{common,linux}/<command>.md`). The examples are community-written typical usage, not ours;
this file documents how each became a command line, so the derivation can be checked. The tables
below are generated from the pages and the `run.sh` scripts by `make_review.py` (this text is
`make_review_rules.md`); regenerate after changing a script:
`python3 -I make_review.py [validation summary]`.

## Files and how to run

- `fixtures.sh WORK` - creates `WORK/fixtures` (shared test data, ~5 MB, deterministic).
- `<command>/setup.sh` - fresh app state in `WORK/<command>` (`$A`): HOME and every XDG dir, TMPDIR,
  app-specific state (keys, servers, daemons, project copies, pinned configs).
- `<command>/run.sh` - the examples, in page order, one `ex N '...'` line each.
- `<command>/teardown.sh` (when the app starts something) - stops servers/daemons.
- `run_app.sh APP` - setup, run, teardown in that order.
- `common/lib.sh` - the environment and the `x` / `ex` functions every script uses;
  `common/pty_run.py` - the terminal; `common/http_server.py` - the local HTTP server;
  `common/gen_fixtures.py` - generated fixtures; `common/*_env.sh` - per-app environment shared
  by an app's scripts.

Environment: `WORK` (after `fixtures.sh WORK`), `BIN` = the program binary, `WRAP` = optional
wrapper prefix (the oracle recorder), `VORTEX_TIMEOUT` (60 s default per example),
`VORTEX_HTTP_PORT` (18080), `VORTEX_ATUIN_PORT` (18888), `VORTEX_SCCACHE_PORT` (18226).

```
bash fixtures.sh /path/to/work
WORK=/path/to/work BIN=/usr/bin/rg WRAP= bash run_app.sh rg
cat /path/to/work/rg.status        # "N RC" per example, appended
```

`run.sh` calls the program only as `x ARGS...` = `timeout ... ${WRAP} "$BIN" ARGS...`; other tools
in an example (pipes, git, find, python3) run normally. `setup.sh` calls `"$BIN"` directly
(unwrapped) where it needs the program to prepare state. Each example's terminal output is in
`$A/logs/N.out`. Host requirements: bash, coreutils, util-linux (`setsid`), python3, git, make
and gcc (hyperfine, bear, sccache), Erlang and Node.js (gleam), nmap optional (rustscan).

## Generic rules (applied the same way to every app)

- **T - terminal.** Every example runs as if typed in a terminal: stdout and stderr are a
  pseudo-terminal (120x40, `pty_run.py`, which answers the cursor-position and device-attribute
  queries a terminal emulator answers), stdin is `/dev/null` unless the example pipes into the
  program. Reason: the examples are interactive usage, and these programs change behaviour off a
  terminal (bat turns into cat, colours/grids/progress bars/pagers switch off). The pty is the
  example's controlling terminal, so nothing reaches the user's real terminal. Every example has
  a timeout (60 s unless stated), and runs in a stated working directory inside `WORK`.
- **E - editors, browsers, pagers.** `EDITOR=VISUAL=true`, `BROWSER=echo`, stub `xdg-open` (and
  friends) that print their argument, `PAGER=cat`; a program with its own pager setting gets it
  turned off in its config (procs). An example that "opens the editor/browser" runs with these.
- **K - keyboard.** Interactive *shell sessions* (nu's REPL, `pixi shell`, the shell
  `asciinema record`/`stream` start) get `exit` + Enter typed 2 s after the start (5 s for
  stream), stdin being the pty - the way the descriptions say such a session ends. Nothing else
  is typed anywhere; prompts that read stdin get EOF (= their default answer).
- **L - long-running.** Servers, watchers, live views and endless loops (mdbook serve/watch,
  ruff --watch, sccache's foreground server, py-spy top/record, mcfly train) are stopped with
  SIGINT after 5-10 s; their rc is 124 (timeout) and counts as ok. Where the description is
  about reacting to a change, a fixture file is touched once while it runs.
- **I - non-interactive equivalent.** An example that opens an interactive UI runs with the
  program's own non-interactive mode for the same function, if it has one (sk: filter mode).
  Otherwise it is skipped (skip rule 1).
- **S - secrets.** An example that would prompt for a password uses the program's password-file
  / no-password option instead (sq).
- **U - remote services.** A remote URL becomes the same resource on the local HTTP server
  (`http://127.0.0.1:$HTTP_PORT/...`, serving `fixtures/www`); account/sync examples use a
  local server instance of the program when it ships one (atuin).
- **N - network scans** target only 127.0.0.1 / localhost.
- **P - downloads.** Only from public package indexes (PyPI, conda-forge, hex.pm,
  static.rust-lang.org), pinned (exact versions, `exclude-newer` dates, a dated nightly, minimal
  profiles), with every home and cache inside `$A`.
- **R - redirect pages.** A page whose examples only point to other pages (`tldr ruff check`)
  is replaced by the examples of those pages (ruff only).
- **O - outputs and in-place edits.** A placeholder in an output position becomes
  `$O/<placeholder's basename>` (`$O` = `$A/out`, emptied at the start of each run). Examples that
  modify their inputs (formatters, fixers, VCS commands, init in "the current directory") run
  on the app's own copy of the fixture, never on `fixtures/`.
- **Order.** Examples run in page order, each in a fresh shell, with no extra state restored
  between them; a prerequisite the description itself states ("use git checkout on a tag
  before this") is done with the other tool inside the example's line.
- **Placeholder syntax.** `{{[-o|--option]}}` -> the long form (`{{[a|auth]}}` -> `auth`);
  `{{a|b|c}}` value alternatives -> the first (`bash` for shells); a value given as an example
  inside braces (`{{7}}`, `{{size}}`, `{{txt}}`, `{{*/}}`, `{{make clean}}`,
  `{{echo 'nu is executed'}}`) -> verbatim; `python` -> `python3`.
- **Exit status.** `N RC` is appended to `$WORK/<command>.status` for every example run
  (nothing for skipped ones); failures don't stop the run.

## Placeholder mapping

One mapping, the same for every app (`$F` = `WORK/fixtures`, `$A` = the app's dir, `$O` = `$A/out`).
Per-app exceptions are listed in the app's section with the reason.

| placeholder kind | value |
|---|---|
| `path/to/file` (input text file; also `path/to/file_or_directory`) | `$F/tree/docs/process.txt` (Linux `Documentation/process/2.Process.rst`, 497 lines) |
| `path/to/file1 path/to/file2 ...` | `$F/tree/rust/iter/mod.rs $F/tree/linux/lib/sort.c` |
| `path/to/old_file_or_directory`, `.../new_...` | `$F/diff/old.rs`, `$F/diff/new.rs` (core `slice/sort/select.rs` and a sed-edited copy) |
| `path/to/directory` (input) | `$F/tree` |
| `path/to/directory1 path/to/directory2 ...` | `$F/tree/rust $F/tree/linux` |
| `path/to/file.json` | `$F/json/data.json` |
| `path/to/file.csv`; `file1.csv`, `file2.csv` | `$F/csv/people.csv`; `people.csv`, `cities.csv` |
| `path/to/file.c` | `$F/c_project/main.c` (self-contained) |
| `path/to/file.py`, `path/to/script.py` | `busy.py` of `$F/py_project` (CPU loop, 2 s) |
| `path/to/script.nu` | `$F/nu/script.nu` |
| `path/to/binary` | `$F/bin/firmware.bin` (padding + PNG + gzip + zip + tar), as an app copy |
| `path/to/recording.cast` (input) | `$F/cast/demo.cast` |
| any path in an output position, `path/to/project` / `path/to/directory` to create | `$O/<basename>` |
| `pattern`, `regex`, `query`, `search_terms` | `sort` (matches file names, directories, Rust/C/Python/text content) |
| `string` (literal search) | `sort(` |
| `glob`, `filename_glob_pattern` | `*.c` |
| `command` (a shell command to run, store or search for) | `ls` |
| `subcommand` (of the program itself) | the first subcommand the page uses (starship `init`, mcfly `init`, jj `describe`, pixi `init`) |
| `make`, `make target1`, `make clean`, ... | verbatim, in a copy of `$F/c_project` (its Makefile has `all`, `target1`, `target2`, `clean`) |
| `url` / a remote URL | `http://127.0.0.1:$HTTP_PORT/<file>` (rule U) |
| `address`, `ip_or_hostname1,...` | `127.0.0.1`, `127.0.0.1,localhost` (rule N) |
| `name`, `username`; `email`, `name@example.com`; `password` | `vortex`; `vortex@example.com`; `vortex-password` |
| `message`, `project_name`, `trigger_name` | `vortex message`, `vortex_app`, `vortex-trigger` |
| `variable_name=value`, `secret_name=value` | `user=vortex`, `token=vortex-secret` |
| packages / dependencies / toolchains | small, pinned (rule P; per app) |
| `process_id` | the `busy.py` process setup starts |
| `rule_code`, `rule_code1,rule_code2,...` | `F401`, `E501,F401` |
| `revset`, `revsets`, `revset1 revset2 ...`, `operation` | `main`, `main\|feature`, `main feature`, `@-` |

## Fixtures (`fixtures.sh`)

Copied (never modified) from `benching_examples/data/rust_walk_b5655abaf31` and
`.../linux_walk_v6.6`; generated parts use seed 20261208; all mtimes are fixed
(2024-01-01 + 1 min per path, sorted); git history has fixed names and dates.

- `tree/` - the directory tree, a git repo: `rust/{iter,slice,str}` (core), `rust/data_structures`
  (rustc_data_structures), `linux/lib/{sort,list_sort,string,bsearch,rbtree,kstrtox}.c` + 4
  headers, `python/` (5 scripts), `docs/` (3 rustc-book chapters, `process.txt`, `CREDITS.txt`),
  `README.md`, `.gitignore` (`build/`, `*.log`). History: 6 conventional commits on `main`,
  tags v0.1.0 and v0.2.0, branch `feature` (2 commits off v0.1.0). Working copy: one modified
  file, one untracked, ignored `build/output.txt` and `debug.log`, hidden `.hidden/config.txt`.
- `diff/old.rs`, `diff/new.rs`; `csv/people.csv` (200 rows), `csv/cities.csv` (12);
  `json/data.json`; `bin/firmware.bin`; `cast/demo.cast` (asciicast v2, ~1.5 s);
  `history/bash_history` (120 timestamped entries).
- `c_project/` (main.c, util.c, util.h, words.c, Makefile), `py_project/` (pyproject with the
  `uv_build==0.9.30` backend, a package with two Linux scripts, `busy.py`), `rust_project/`
  (no dependencies, one `dyn Trait`), `book/` (mdbook skeleton, 3 rustc-book chapters),
  `nu/script.nu`, `www/` + `server/http_server.py` (GET files, `/api/users`, `/api/users/<id>`,
  POST `/api/echo`, `/api/redirect`; 127.0.0.1 only).

## Skip rules

An example is skipped only if it

1. needs a human at the keyboard: opens an interactive UI (picker, TUI) with no
   non-interactive equivalent (rule I) - shell sessions are not skipped (rule K);
2. uploads/publishes to a remote service or needs an account there (unless rule U provides a
   local server);
3. would scan or contact hosts other than 127.0.0.1 (rule U/N replace targets where possible);
4. modifies the system outside `WORK` (installs, shell rc files - pointed into `$A` instead
   where possible);
5. needs root.

Skipped: asciinema 1 (`auth`, asciinema.org account) and 7 (`upload`), mcfly 2 (`search`, TUI),
zoxide 3 (`query --interactive`, fzf picker), rustscan 5 (nmap `-O`, root).

## Summary

Validation: one pass of setup + run + teardown per app with the nixpkgs build (versions differ from Gentoo's), `WRAP` empty. ok = rc 0 or the program's expected answer (rule L's 124, delta/ruff's 1); FAIL = anything else. None of the 8 failures is a fixture problem: asciinema 5, 6 and binwalk 3-6 use options of the programs' previous major versions; jj 1 an option the validation build lacks; rustup 7 needs the `rust-docs` component the minimal profile leaves out.

| app | tldr examples | run | skipped | validated ok | failed | validated version |
|---|---|---|---|---|---|---|
| hyperfine | 6 | 6 | 0 | 6 | 0 | hyperfine 1.20.0 |
| sq | 8 | 8 | 0 | 8 | 0 | sq 1.3.1 |
| asciinema | 8 | 6 | 2 | 4 | 2 | asciinema 3.1.0 |
| binwalk | 6 | 6 | 0 | 2 | 4 | binwalk 3.1.0 |
| sk | 4 | 4 | 0 | 4 | 0 | sk 0.20.5 |
| atuin | 6 | 6 | 0 | 6 | 0 | atuin 18.10.0 |
| mcfly | 6 | 5 | 1 | 5 | 0 | mcfly 0.9.3 |
| nu | 4 | 4 | 0 | 4 | 0 | nu 0.108.0 |
| starship | 8 | 8 | 0 | 8 | 0 | starship 1.24.2 |
| zoxide | 6 | 5 | 1 | 5 | 0 | zoxide 0.9.9 |
| mdbook | 5 | 5 | 0 | 5 | 0 | mdbook v0.4.52 |
| gleam | 8 | 8 | 0 | 8 | 0 | gleam 1.16.0 |
| uv | 8 | 8 | 0 | 8 | 0 | uv 0.9.30 |
| bear | 5 | 5 | 0 | 5 | 0 | bear 3.1.6 |
| delta | 7 | 7 | 0 | 7 | 0 | delta 0.18.2 |
| pixi | 7 | 7 | 0 | 7 | 0 | pixi 0.59.0 |
| prek | 5 | 5 | 0 | 5 | 0 | prek 0.2.17 |
| py-spy | 4 | 4 | 0 | 4 | 0 | py-spy 0.4.0 |
| ruff | 10 | 10 | 0 | 10 | 0 | ruff 0.14.6 |
| rustup | 7 | 7 | 0 | 6 | 1 | rustup 1.28.2 |
| sccache | 4 | 4 | 0 | 4 | 0 | sccache 0.12.0 |
| watchman | 8 | 8 | 0 | 8 | 0 | watchman 2025.10.13.00 |
| git-cliff | 5 | 5 | 0 | 5 | 0 | git-cliff 2.10.1 |
| jj | 8 | 8 | 0 | 7 | 1 | jj 0.35.0 |
| rustscan | 8 | 7 | 1 | 7 | 0 | rustscan 2.3.0 |
| hurl | 6 | 6 | 0 | 6 | 0 | hurl 7.1.0 |
| xsv | 6 | 6 | 0 | 6 | 0 | xsv 0.13.0 (nixos-24.05) |
| bat | 8 | 8 | 0 | 8 | 0 | bat 0.26.1 |
| eza | 8 | 8 | 0 | 8 | 0 | eza 0.23.4 |
| fd | 8 | 8 | 0 | 8 | 0 | fd 10.3.0 |
| lsd | 8 | 8 | 0 | 8 | 0 | lsd 1.2.0 |
| rg | 8 | 8 | 0 | 8 | 0 | ripgrep 15.1.0 |
| dust | 7 | 7 | 0 | 7 | 0 | Dust 1.2.4 |
| procs | 6 | 6 | 0 | 6 | 0 | procs 0.14.10 |
| **total** | 226 | 221 | 5 | 213 | 8 | |

## Apps


### hyperfine

Page: `common/hyperfine.md` (6 examples). Validated with nixpkgs `hyperfine` (hyperfine 1.20.0).

Setup: Copy of `c_project` (`$A/c`); every example runs there.

Variables in run.sh: `TMO=240`

Overrides / notes:

- Timeout 240 s per example (benchmarks of a C build).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `hyperfine '{{make}}'` | `x 'make'` | cwd `$A/c` | 0 ok |
| 2 | `hyperfine '{{make target1}}' '{{make target2}}'` | `x 'make target1' 'make target2'` | cwd `$A/c` | 0 ok |
| 3 | `hyperfine {{[-m\|--min-runs]}} {{7}} '{{make}}'` | `x --min-runs 7 'make'` | cwd `$A/c` | 0 ok |
| 4 | `hyperfine {{[-w\|--warmup]}} {{5}} '{{make}}'` | `x --warmup 5 'make'` | cwd `$A/c` | 0 ok |
| 5 | `hyperfine {{[-p\|--prepare]}} '{{make clean}}' '{{make}}'` | `x --prepare 'make clean' 'make'` | cwd `$A/c` | 0 ok |
| 6 | `hyperfine {{[-p\|--prepare]}} '{{make clean}}' {{[-P\|--parameter-scan]}} {{num_threads}} {{1}} {{10}} '{{make --jobs {num_threads}}}'` | `x --prepare 'make clean' --parameter-scan num_threads 1 10 'make --jobs {num_threads}'` | cwd `$A/c` | 0 ok |

### sq

Page: `common/sq.md` (8 examples). Validated with nixpkgs `sequoia-sq` (sq 1.3.1).

Setup: Generates a signer key in the app's own key store (`sq key generate --without-password`), exports its cert to `$A/signer.asc`, signs the generic text file detached (`$A/file.sig`) and cleartext (`$A/file.cleartext.asc`), writes `$A/password.txt`. Key generation is random (sq has no seed).

Variables in run.sh: `T=$F/tree/docs/process.txt`

Overrides / notes:

- 1, 2, 6: rule S - `--with-password` -> `--with-password-file`, decrypt gets `--password-file`, key generation `--without-password` (all would prompt).
- 4, 5: `path/to/signer.asc`, `path/to/file.sig`, the cleartext-signed `path/to/file` are setup's files.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `sq encrypt --with-password --without-signature {{path/to/file}} --output {{path/to/file.pgp}}` | `x encrypt --with-password-file "$A/password.txt" --without-signature "$T" --output "$O/file.pgp"` | cwd `$A` | 0 ok |
| 2 | `sq decrypt {{path/to/file.pgp}} --output {{path/to/file}}` | `x --password-file "$A/password.txt" decrypt "$O/file.pgp" --output "$O/file"` | cwd `$A` | 0 ok |
| 3 | `sq inspect {{path/to/file.pgp}}` | `x inspect "$O/file.pgp"` | cwd `$A` | 0 ok |
| 4 | `sq verify --signer-file {{path/to/signer.asc}} --signature-file {{path/to/file.sig}} {{path/to/file}}` | `x verify --signer-file "$A/signer.asc" --signature-file "$A/file.sig" "$T"` | cwd `$A` | 0 ok |
| 5 | `sq verify --signer-file {{path/to/signer.asc}} --cleartext {{path/to/file}}` | `x verify --signer-file "$A/signer.asc" --cleartext "$A/file.cleartext.asc"` | cwd `$A` | 0 ok |
| 6 | `sq key generate --own-key --name {{name}} --email {{name@example.com}}` | `x key generate --own-key --name vortex --email vortex@example.com --without-password` | cwd `$A` | 0 ok |
| 7 | `sq {{key\|cert}} list` | `x key list` | cwd `$A` | 0 ok |
| 8 | `sq config inspect paths` | `x config inspect paths` | cwd `$A` | 0 ok |

### asciinema

Page: `common/asciinema.md` (8 examples). Validated with nixpkgs `asciinema_3` (asciinema 3.1.0).

Setup: Starts the local HTTP server (`fixtures/www` on 127.0.0.1:$HTTP_PORT); teardown stops it.

Overrides / notes:

- 2, 5, 8: rule K - the recorded/streamed shell gets `exit` typed after 2 s (5 s for stream).
- 4: rule U - `https://asciinema.org/a/{{cast_id}}` -> the fixture cast served locally.
- 5 and 6 are asciinema 2 syntax: 3.x requires a file for `record` and two files for `cat` (concatenation), so both fail with a usage error on 3.x.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `asciinema {{[a\|auth]}}` | SKIPPED: auth - associates the install with an asciinema.org account | | |
| 2 | `asciinema {{[r\|record]}} {{path/to/recording.cast}}` | `x record "$O/recording.cast"` | cwd `$O`, KEYS=exit\r | 0 ok |
| 3 | `asciinema {{[p\|play]}} {{path/to/recording.cast}}` | `x play "$F/cast/demo.cast"` | cwd `$O` | 0 ok |
| 4 | `asciinema {{[p\|play]}} https://asciinema.org/a/{{cast_id}}` | `x play "http://127.0.0.1:$HTTP_PORT/demo.cast"` | cwd `$O` | 0 ok |
| 5 | `asciinema {{[r\|record]}} {{[-i\|--idle-time-limit]}} 2.5` | `x record --idle-time-limit 2.5` | cwd `$O`, KEYS=exit\r | **2 FAIL** |
| 6 | `asciinema {{[ca\|cat]}} {{path/to/recording.cast}}` | `x cat "$F/cast/demo.cast"` | cwd `$O` | **2 FAIL** |
| 7 | `asciinema {{[u\|upload]}} {{path/to/recording.cast}}` | SKIPPED: upload - publishes to asciinema.org | | |
| 8 | `asciinema {{[st\|stream]}} --local` | `x stream --local` | cwd `$O`, KEYS=exit\r, KEYS_DELAY=5 | 0 ok |

### binwalk

Page: `common/binwalk.md` (6 examples). Validated with nixpkgs `binwalk` (binwalk 3.1.0).

Setup: Copies `fixtures/bin/firmware.bin` (padding + PNG + gzip + zip + tar) to `$A/firmware.bin`, since `-E -J` writes `<binary>.png` next to its input. Examples run in `$O`.

Variables in run.sh: `B=$A/firmware.bin`

Overrides / notes:

- The page is written for binwalk 2 (Python): `--depth`, `--dd`, `--save`, `--signature`, `--opcodes` don't exist in binwalk 3.x (Rust), so 3-6 fail with a usage error.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `binwalk {{path/to/binary}}` | `x "$B"` | cwd `$O` | 0 ok |
| 2 | `binwalk {{[-e\|--extract]}} {{[-C\|--directory]}} {{path/to/output_directory}} {{path/to/binary}}` | `x --extract --directory "$O/output_directory" "$B"` | cwd `$O` | 0 ok |
| 3 | `binwalk {{[-e\|--extract]}} {{[-M\|--matryoshka]}} {{[-d\|--depth]}} 2 {{path/to/binary}}` | `x --extract --matryoshka --depth 2 "$B"` | cwd `$O` | **2 FAIL** |
| 4 | `binwalk {{[-D\|--dd]}} '{{png image:png}}' {{path/to/binary}}` | `x --dd "png image:png" "$B"` | cwd `$O` | **2 FAIL** |
| 5 | `binwalk {{[-E\|--entropy]}} {{[-J\|--save]}} {{path/to/binary}}` | `x --entropy --save "$B"` | cwd `$O` | **2 FAIL** |
| 6 | `binwalk {{[-E\|--entropy]}} {{[-B\|--signature]}} {{[-A\|--opcodes]}} {{path/to/binary}}` | `x --entropy --signature --opcodes "$B"` | cwd `$O` | **2 FAIL** |

### sk

Page: `common/sk.md` (4 examples). Validated with nixpkgs `skim` (sk 0.20.5).

Setup: Nothing app-specific.

Overrides / notes:

- Rule I: the interactive finder -> filter mode: no query -> `--filter ""`, `--query Q` -> `--filter Q`; `--multi` kept.
- 3: without piped input sk lists the current directory with its default command (`find .`); stdin isn't a terminal here, so that list is piped in.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `find {{path/to/directory}} -type f \| sk` | `find "$F/tree" -type f \| x --filter ""` | cwd `$F/tree` | 0 ok |
| 2 | `ps aux \| sk` | `ps aux \| x --filter ""` | cwd `$F/tree` | 0 ok |
| 3 | `sk --query "{{query}}"` | `find . \| x --filter "sort"` | cwd `$F/tree` | 0 ok |
| 4 | `find {{path/to/directory}} -type f \| sk --multi >{{path/to/file}}` | `find "$F/tree" -type f \| x --multi --filter "" >"$O/file"` | cwd `$F/tree` | 0 ok |

### atuin

Page: `common/atuin.md` (6 examples). Validated with nixpkgs `atuin` (atuin 18.10.0).

Setup: Client config (`sync_address` = local server, no auto-sync, no update check) and a local `atuin server` (sqlite, 127.0.0.1:$ATUIN_PORT, open registration), started in the background; teardown stops it. `~/.bash_history` = `fixtures/history/bash_history` (120 entries).

Variables in run.sh: `ATUIN_SESSION=019400000000700080000000000a7019`

Overrides / notes:

- 1: runs in an interactive `bash -i` on the pty (the init script is for interactive shells).
- 2-6: `ATUIN_SESSION` set to a fixed value - the variable example 1 would have put in the user's shell.
- 4-6: rule U - the account lives on the local server.
- 5: logging in "on another machine": the session file left by `register` is removed with `rm` first.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `eval "$(atuin init {{bash\|zsh\|fish}})"` | `bash -ic 'eval "$(x init bash)"'` | cwd `$A` | 0 ok |
| 2 | `atuin import auto` | `x import auto` | cwd `$A` | 0 ok |
| 3 | `atuin search {{command}}` | `x search ls` | cwd `$A` | 0 ok |
| 4 | `atuin register {{[-u\|--username]}} {{username}} {{[-e\|--email]}} {{email}} {{[-p\|--password]}} {{password}}` | `x register --username vortex --email vortex@example.com --password vortex-password` | cwd `$A` | 0 ok |
| 5 | `atuin login {{[-u\|--username]}} {{username}} {{[-p\|--password]}} {{password}}` | `rm -f "$XDG_DATA_HOME/atuin/session" && x login --username vortex --password vortex-password` | cwd `$A` | 0 ok |
| 6 | `atuin sync` | `x sync` | cwd `$A` | 0 ok |

### mcfly

Page: `common/mcfly.md` (6 examples). Validated with nixpkgs `mcfly` (mcfly 0.9.3).

Setup: Nothing app-specific (history = `fixtures/history/bash_history`); `MCFLY_HISTORY`, `MCFLY_SESSION_ID` set.

Variables in run.sh: `MCFLY_HISTORY=$HOME/.bash_history`, `MCFLY_SESSION_ID=vortex`

Overrides / notes:

- 4: old directory = the tree, new directory = `$O/new_directory` (mcfly only rewrites its database).
- 5: `train` loops forever (developer tool) - rule L, SIGINT after 10 s.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `mcfly init {{bash\|fish\|zsh}}` | `x init bash` | cwd `$A` | 0 ok |
| 2 | `mcfly search --results 20 "{{search_terms}}"` | SKIPPED: search - interactive TUI picker, no non-interactive mode | | |
| 3 | `mcfly add "{{command}}"` | `x add "ls"` | cwd `$A` | 0 ok |
| 4 | `mcfly move "{{path/to/old_directory}}" "{{path/to/new_directory}}"` | `x move "$F/tree" "$O/new_directory"` | cwd `$A` | 0 ok |
| 5 | `mcfly train` | `x train` | cwd `$A`, TMO=10, SIG=INT | 124 ok (expected) |
| 6 | `mcfly help {{subcommand}}` | `x help init` | cwd `$A` | 0 ok |

### nu

Page: `common/nu.md` (4 examples). Validated with nixpkgs `nushell` (nu 0.108.0).

Setup: Nothing app-specific. `fixtures/nu/script.nu` reads the tree, the CSV and the JSON fixtures.

Overrides / notes:

- 1: rule K - the REPL gets `exit` typed after 2 s.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `nu` | `x` | cwd `$F/tree`, KEYS=exit\r | 0 ok |
| 2 | `nu {{[-c\|--commands]}} "{{echo 'nu is executed'}}"` | `x --commands "echo 'nu is executed'"` | cwd `$F/tree` | 0 ok |
| 3 | `nu {{path/to/script.nu}}` | `x "$F/nu/script.nu"` | cwd `$F/tree` | 0 ok |
| 4 | `nu --log-level {{error\|warn\|info\|debug\|trace}} {{path/to/script.nu}}` | `x --log-level error "$F/nu/script.nu"` | cwd `$F/tree` | 0 ok |

### starship

Page: `common/starship.md` (8 examples). Validated with nixpkgs `starship` (starship 1.24.2).

Setup: Nothing app-specific; examples run in the tree (a git repo with Rust/Python files: git, rust, python modules apply). `STARSHIP_SHELL=bash`.

Variables in run.sh: `STARSHIP_SHELL=bash`

Overrides / notes:

- 5: rule E (`EDITOR=true`); 6: rule E (browser stub prints the prefilled issue URL; nothing is sent).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `starship init {{bash\|elvish\|fish\|ion\|powershell\|tcsh\|zsh\|nu\|xonsh\|cmd}}` | `x init bash` | cwd `$F/tree` | 0 ok |
| 2 | `starship explain` | `x explain` | cwd `$F/tree` | 0 ok |
| 3 | `starship print-config` | `x print-config` | cwd `$F/tree` | 0 ok |
| 4 | `starship module --list` | `x module --list` | cwd `$F/tree` | 0 ok |
| 5 | `starship config` | `x config` | cwd `$F/tree` | 0 ok |
| 6 | `starship bug-report` | `x bug-report` | cwd `$F/tree` | 0 ok |
| 7 | `starship completions {{bash\|elvish\|fish\|powershell\|zsh}}` | `x completions bash` | cwd `$F/tree` | 0 ok |
| 8 | `starship {{subcommand}} --help` | `x init --help` | cwd `$F/tree` | 0 ok |

### zoxide

Page: `common/zoxide.md` (6 examples). Validated with nixpkgs `zoxide` (zoxide 0.9.9).

Setup: Database: `zoxide add` of every directory of the tree (sorted).

Overrides / notes:

- 1, 2: the bare stand-ins `string`, `string1 string2` are filled like `{{pattern}}`: `sort`, `rust sort`.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `zoxide query string` | `x query sort` | cwd `$F/tree` | 0 ok |
| 2 | `zoxide query string1 string2` | `x query rust sort` | cwd `$F/tree` | 0 ok |
| 3 | `zoxide query {{[-i\|--interactive]}}` | SKIPPED: query --interactive - interactive picker (fzf) | | |
| 4 | `zoxide add {{path/to/directory}}` | `x add "$F/tree"` | cwd `$F/tree` | 0 ok |
| 5 | `zoxide remove {{path/to/directory}}` | `x remove "$F/tree"` | cwd `$F/tree` | 0 ok |
| 6 | `zoxide init {{bash\|elvish\|fish\|nushell\|posix\|powershell\|tcsh\|xonsh\|zsh}}` | `x init bash` | cwd `$F/tree` | 0 ok |

### mdbook

Page: `linux/mdbook.md` (5 examples). Validated with nixpkgs `mdbook` (mdbook v0.4.52).

Setup: Copy of `fixtures/book` (`$A/book`).

Overrides / notes:

- 1: "current directory" = a fresh empty `$O/here`; the init prompts read EOF -> defaults.
- 4, 5: rule L - SIGINT after 8 s; `src/chapter_1.md` is touched after 3 s (rebuild on change). serve listens on localhost:3000.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `mdbook init` | `x init` | cwd `$O/here` | 0 ok |
| 2 | `mdbook init {{path/to/directory}}` | `x init "$O/directory"` | cwd `$A` | 0 ok |
| 3 | `mdbook clean` | `x clean` | cwd `$A/book` | 0 ok |
| 4 | `mdbook serve` | `(sleep 3; touch src/chapter_1.md) & x serve` | cwd `$A/book`, TMO=8, SIG=INT | 124 ok (expected) |
| 5 | `mdbook watch` | `(sleep 3; touch src/chapter_1.md) & x watch` | cwd `$A/book`, TMO=8, SIG=INT | 124 ok (expected) |

### gleam

Page: `common/gleam.md` (8 examples). Validated with nixpkgs `gleam erlang nodejs rebar3` (gleam 1.16.0).

Setup: `gleam new proj` in `$A` with dependencies pinned exactly (rule P); examples 2-8 run there. Needs Erlang (and Node.js for 4). Downloads the pinned hex packages.

Variables in run.sh: `TMO=300`

Overrides / notes:

- 4: `{{platform}}` -> `javascript`, `{{runtime}}` -> `nodejs`.
- 5: `{{dependency_name}}` -> `gleam_json@3.1.0`.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `gleam new {{project_name}}` | `x new vortex_app` | cwd `$O` | 0 ok |
| 2 | `gleam run` | `x run` | cwd `$A/proj` | 0 ok |
| 3 | `gleam build` | `x build` | cwd `$A/proj` | 0 ok |
| 4 | `gleam run --target {{platform}} --runtime {{runtime}}` | `x run --target javascript --runtime nodejs` | cwd `$A/proj` | 0 ok |
| 5 | `gleam add {{dependency_name}}` | `x add "gleam_json@$GLEAM_JSON_VERSION"` | cwd `$A/proj` | 0 ok |
| 6 | `gleam test` | `x test` | cwd `$A/proj` | 0 ok |
| 7 | `gleam format` | `x format` | cwd `$A/proj` | 0 ok |
| 8 | `gleam check` | `x check` | cwd `$A/proj` | 0 ok |

### uv

Page: `common/uv.md` (8 examples). Validated with nixpkgs `uv` (uv 0.9.30).

Setup: Copy of `py_project` (`$A/proj`); `UV_PYTHON_DOWNLOADS=never` (system python3), `UV_EXCLUDE_NEWER=2026-11-01T00:00:00Z`. Downloads `six` and `uv_build` from PyPI.

Variables in run.sh: `TMO=300`

Overrides / notes:

- 1: "current directory" = a fresh empty `$O/here`.
- 3, 4: `{{package}}` -> `six==1.17.0` / `six`.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `uv init` | `x init` | cwd `$O/here` | 0 ok |
| 2 | `uv init {{path/to/directory}}` | `x init "$O/directory"` | cwd `$O` | 0 ok |
| 3 | `uv add {{package}}` | `x add "six==1.17.0"` | cwd `$A/proj` | 0 ok |
| 4 | `uv remove {{package}}` | `x remove six` | cwd `$A/proj` | 0 ok |
| 5 | `uv run {{path/to/script.py\|command}}` | `x run busy.py` | cwd `$A/proj` | 0 ok |
| 6 | `uv sync` | `x sync` | cwd `$A/proj` | 0 ok |
| 7 | `uv lock` | `x lock` | cwd `$A/proj` | 0 ok |
| 8 | `uv build` | `x build` | cwd `$A/proj` | 0 ok |

### bear

Page: `common/bear.md` (5 examples). Validated with nixpkgs `bear` (bear 3.1.6).

Setup: Copy of `c_project` (`$A/c`).

Overrides / notes:

- `{{make}}` -> `make -B`: on an up-to-date tree `make` compiles nothing and there is nothing to record.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `bear -- {{make}}` | `x -- make -B` | cwd `$A/c` | 0 ok |
| 2 | `bear --output {{path/to/compile_commands.json}} -- {{make}}` | `x --output "$O/compile_commands.json" -- make -B` | cwd `$A/c` | 0 ok |
| 3 | `bear --append -- {{make}}` | `x --append -- make -B` | cwd `$A/c` | 0 ok |
| 4 | `bear --verbose -- {{make}}` | `x --verbose -- make -B` | cwd `$A/c` | 0 ok |
| 5 | `bear --force-preload -- {{make}}` | `x --force-preload -- make -B` | cwd `$A/c` | 0 ok |

### delta

Page: `common/delta.md` (7 examples). Validated with nixpkgs `delta` (delta 0.18.2).

Setup: Nothing app-specific.

Variables in run.sh: `D1=$F/diff/old.rs`, `D2=$F/diff/new.rs`

Overrides / notes:

- 1-5 exit 1 when the files differ (like diff) - expected. candidates.tsv counts 9 examples for this package: it also counted `git-delta.md`, which is git-extras' `git delta`, not this program.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `delta {{path/to/old_file_or_directory}} {{path/to/new_file_or_directory}}` | `x "$D1" "$D2"` | cwd `$A` | 1 ok (expected) |
| 2 | `delta {{[-n\|--line-numbers]}} {{path/to/old_file_or_directory}} {{path/to/new_file_or_directory}}` | `x --line-numbers "$D1" "$D2"` | cwd `$A` | 1 ok (expected) |
| 3 | `delta {{[-s\|--side-by-side]}} {{path/to/old_file_or_directory}} {{path/to/new_file_or_directory}}` | `x --side-by-side "$D1" "$D2"` | cwd `$A` | 1 ok (expected) |
| 4 | `delta --no-gitconfig {{path/to/old_file_or_directory}} {{path/to/new_file_or_directory}}` | `x --no-gitconfig "$D1" "$D2"` | cwd `$A` | 1 ok (expected) |
| 5 | `delta --hyperlinks {{path/to/old_file_or_directory}} {{path/to/new_file_or_directory}}` | `x --hyperlinks "$D1" "$D2"` | cwd `$A` | 1 ok (expected) |
| 6 | `delta --show-config` | `x --show-config` | cwd `$A` | 0 ok |
| 7 | `delta --list-languages` | `x --list-languages` | cwd `$A` | 0 ok |

### pixi

Page: `common/pixi.md` (7 examples). Validated with nixpkgs `pixi` (pixi 0.59.0).

Setup: Workspace `$A/proj/pixi.toml`: conda-forge, linux-64, `exclude-newer = 2026-11-01`, task `hello`. Downloads two small conda-forge packages.

Variables in run.sh: `TMO=300`

Overrides / notes:

- 2: `{{dependency1 dependency2 ...}}` -> `zlib==1.3.1 bzip2==1.0.8`.
- 3: rule K - the shell gets `exit` typed after 2 s.
- 5: `pixi task {{command}}` -> `list` (`task`'s own subcommand; none on the page).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `pixi init {{path/to/project}}` | `x init "$O/project"` | cwd `$O` | 0 ok |
| 2 | `pixi add {{dependency1 dependency2 ...}}` | `x add "zlib==1.3.1" "bzip2==1.0.8"` | cwd `$A/proj` | 0 ok |
| 3 | `pixi shell` | `x shell` | cwd `$A/proj`, KEYS=exit\r | 0 ok |
| 4 | `pixi run {{task}}` | `x run hello` | cwd `$A/proj` | 0 ok |
| 5 | `pixi task {{command}}` | `x task list` | cwd `$A/proj` | 0 ok |
| 6 | `pixi clean` | `x clean` | cwd `$A/proj` | 0 ok |
| 7 | `pixi {{command}} --help` | `x init --help` | cwd `$A/proj` | 0 ok |

### prek

Page: `common/prek.md` (5 examples). Validated with nixpkgs `prek` (prek 0.2.17).

Setup: Copy of the tree repo (`$A/repo`) with a `.pre-commit-config.yaml`: prek `meta` hooks, a hook from a local git repository `$A/hookrepo` (tags v1.0.0, v1.1.0) and a `local` python hook; three files staged. No network: `auto-update` resolves the local repository.

Overrides / notes:

- prek >= 0.3 also has `repo: builtin` hooks (Rust implementations); not used because 0.2.x rejects the config (would make the validation build fail).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `prek install` | `x install` | cwd `$A/repo` | 0 ok |
| 2 | `prek run` | `x run` | cwd `$A/repo` | 0 ok |
| 3 | `prek run {{[-a\|--all-files]}}` | `x run --all-files` | cwd `$A/repo` | 0 ok |
| 4 | `prek cache clean` | `x cache clean` | cwd `$A/repo` | 0 ok |
| 5 | `prek auto-update` | `x auto-update` | cwd `$A/repo` | 0 ok |

### py-spy

Page: `common/py-spy.md` (4 examples). Validated with nixpkgs `py-spy` (py-spy 0.4.0).

Setup: Starts `python3 busy.py 0` (endless CPU loop; it allows any process to ptrace it, so no root is needed under `ptrace_scope=1`); teardown kills it.

Variables in run.sh: `PID=$(cat $A/target.pid)`

Overrides / notes:

- `{{process_id}}` = that process; `python` -> `python3`.
- 1, 2: the live view reads the terminal: stdin is the pty (`TTYIN=1`).
- 1, 3: rule L - SIGINT after 5 s (record writes the SVG on SIGINT).
- 2 occasionally exits 1 (`No child processes`) after profiling the whole run - a py-spy race when the child exits (1 of 4 validation runs).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `py-spy top {{[-p\|--pid]}} {{process_id}}` | `x top --pid "$PID"` | cwd `$O`, TTYIN=1, TMO=5, SIG=INT | 124 ok (expected) |
| 2 | `py-spy top -- python {{path/to/file.py}}` | `x top -- python3 "$F/py_project/busy.py"` | cwd `$O`, TTYIN=1 | 0 ok |
| 3 | `py-spy record {{[-o\|--output]}} {{path/to/profile.svg}} {{[-p\|--pid]}} {{process_id}}` | `x record --output "$O/profile.svg" --pid "$PID"` | cwd `$O`, TMO=5, SIG=INT | 124 ok (expected) |
| 4 | `py-spy dump {{[-p\|--pid]}} {{process_id}}` | `x dump --pid "$PID"` | cwd `$O` | 0 ok |

### ruff

Page: `common/ruff-check.md`, `common/ruff-format.md` (10 examples). Validated with nixpkgs `ruff` (ruff 0.14.6).

Setup: Copy of `py_project` (`$A/proj`; contains two Linux `scripts/*.py`, so the linter has findings). All examples run there.

Variables in run.sh: `P1=src/vortex_demo/spdxcheck.py`, `P2=src/vortex_demo/checkkconfigsymbols.py`

Overrides / notes:

- Rule R: `ruff.md`'s two examples are `tldr ruff check` / `tldr ruff format`; the examples of those two pages run instead (check 1-7, format 8-10).
- 3: rule L - `--watch`, a file touched after 2 s, SIGINT after 5 s.
- Exit 1 = violations found / files would be reformatted - expected.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `ruff check {{path/to/file_or_directory1 path/to/file_or_directory2 ...}}` | `x check "$P1" "$P2"` | cwd `$A/proj` | 1 ok (expected) |
| 2 | `ruff check --fix` | `x check --fix` | cwd `$A/proj` | 1 ok (expected) |
| 3 | `ruff check --watch` | `(sleep 2; touch "$P1") & x check --watch` | cwd `$A/proj`, TMO=5, SIG=INT | 124 ok (expected) |
| 4 | `ruff check --select {{ALL\|rule_code1,rule_code2,...}}` | `x check --select ALL` | cwd `$A/proj` | 1 ok (expected) |
| 5 | `ruff check --extend-select {{rule_code1,rule_code2,...}}` | `x check --extend-select E501,F401` | cwd `$A/proj` | 1 ok (expected) |
| 6 | `ruff check --ignore {{rule_code1,rule_code2,...}}` | `x check --ignore E501,F401` | cwd `$A/proj` | 1 ok (expected) |
| 7 | `ruff check --select {{rule_code}} --add-noqa` | `x check --select F401 --add-noqa` | cwd `$A/proj` | 0 ok |
| 8 | `ruff format {{path/to/file_or_directory1 path/to/file_or_directory2 ...}}` | `x format "$P1" "$P2"` | cwd `$A/proj` | 0 ok |
| 9 | `ruff format --check` | `x format --check` | cwd `$A/proj` | 1 ok (expected) |
| 10 | `ruff format --diff` | `x format --diff` | cwd `$A/proj` | 1 ok (expected) |

### rustup

Page: `common/rustup.md` (7 examples). Validated with nixpkgs `rustup` (rustup 1.28.2).

Setup: `RUSTUP_HOME`, `CARGO_HOME` in `$A`; `rustup set profile minimal`, auto-self-update off; copy of `rust_project` (`$A/proj`, no dependencies), where the examples run. Example 1 downloads the minimal nightly (~110 MB).

Variables in run.sh: `N=$RUSTUP_TOOLCHAIN_PIN`

Overrides / notes:

- `nightly` -> `nightly-2026-11-01` (rule P); `{{toolchain}}` -> the same.
- 7: fails - the minimal profile has no `rust-docs` (needs a decision, see the report).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `rustup install nightly` | `x install "$N"` | cwd `$A/proj`, TMO=900 | 0 ok |
| 2 | `rustup default nightly` | `x default "$N"` | cwd `$A/proj` | 0 ok |
| 3 | `rustup override set nightly` | `x override set "$N"` | cwd `$A/proj` | 0 ok |
| 4 | `rustup update` | `x update` | cwd `$A/proj`, TMO=300 | 0 ok |
| 5 | `rustup show` | `x show` | cwd `$A/proj` | 0 ok |
| 6 | `rustup run {{toolchain}} cargo build` | `x run "$N" cargo build` | cwd `$A/proj`, TMO=300 | 0 ok |
| 7 | `rustup doc` | `x doc` | cwd `$A/proj` | **1 FAIL** |

### sccache

Page: `common/sccache.md` (4 examples). Validated with nixpkgs `sccache` (sccache 0.12.0).

Setup: Nothing app-specific; `SCCACHE_DIR` in `$A`, server port 18226 (never the user's server); teardown stops the server.

Overrides / notes:

- 3: rule L - the foreground server runs until stopped: SIGINT after 5 s.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `sccache {{[-s\|--show-stats]}}` | `x --show-stats` | cwd `$O` | 0 ok |
| 2 | `sccache gcc {{path/to/file.c}}` | `x gcc "$F/c_project/main.c"` | cwd `$O` | 0 ok |
| 3 | `sccache --stop-server; SCCACHE_LOG=trace SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 sccache` | `x --stop-server; SCCACHE_LOG=trace SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 x` | cwd `$O`, TMO=5, SIG=INT | 124 ok (expected) |
| 4 | `sccache --dist-status` | `x --dist-status` | cwd `$O` | 0 ok |

### watchman

Page: `common/watchman.md` (8 examples). Validated with nixpkgs `watchman` (watchman 2025.10.13.00).

Setup: `WATCHMAN_CONFIG_FILE=$A/watchman.json` (accepts a niced daemon); teardown shuts the daemon down.

Variables in run.sh: `WMO=--sockname=$A/state/sock --statefile=$A/state/state --logfile=$A/state/log --pidfile=$A/state/pid`, `D=$F/tree`

Overrides / notes:

- Every call names the daemon's socket, state, log and pid files in `$A/state` (`$WMO`).
- 2: `'{{pattern}}'` is a filename glob here -> the generic glob `*.c`; `{{command}}` -> `ls`.
- Page order is kept: 6, 7 run after `watch-del-all`.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `watchman watch-project {{path/to/directory}}` | `x $WMO watch-project "$D"` | cwd `$A` | 0 ok |
| 2 | `watchman -- trigger {{path/to/watched_directory}} {{trigger_name}} '{{pattern}}' -- {{command}}` | `x $WMO -- trigger "$D" vortex-trigger "*.c" -- ls` | cwd `$A` | 0 ok |
| 3 | `watchman watch-list` | `x $WMO watch-list` | cwd `$A` | 0 ok |
| 4 | `watchman watch-del {{path/to/watched_directory}}` | `x $WMO watch-del "$D"` | cwd `$A` | 0 ok |
| 5 | `watchman watch-del-all` | `x $WMO watch-del-all` | cwd `$A` | 0 ok |
| 6 | `watchman trigger-list {{path/to/watched_directory}}` | `x $WMO trigger-list "$D"` | cwd `$A` | 0 ok |
| 7 | `watchman trigger-del {{path/to/watched_directory}} {{trigger_name}}` | `x $WMO trigger-del "$D" vortex-trigger` | cwd `$A` | 0 ok |
| 8 | `watchman shutdown-server` | `x $WMO shutdown-server` | cwd `$A` | 0 ok |

### git-cliff

Page: `common/git-cliff.md` (5 examples). Validated with nixpkgs `git-cliff` (git-cliff 2.10.1).

Setup: Copy of the tree repo (`$A/repo`, conventional commits, tags v0.1.0, v0.2.0, unreleased commits).

Overrides / notes:

- `git cliff` runs the `git-cliff` binary directly (what git would exec).
- 3: the description's prerequisite (check out a tag) is done with git, then undone.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `git cliff >{{CHANGELOG.md}}` | `x >"$O/CHANGELOG.md"` | cwd `$A/repo` | 0 ok |
| 2 | `git cliff {{[-l\|--latest]}}` | `x --latest` | cwd `$A/repo` | 0 ok |
| 3 | `git cliff --current` | `git checkout -q v0.2.0 && { x --current; r=$?; git checkout -q main; exit $r; }` | cwd `$A/repo` | 0 ok |
| 4 | `git cliff {{[-u\|--unreleased]}}` | `x --unreleased` | cwd `$A/repo` | 0 ok |
| 5 | `git cliff {{[-i\|--init]}}` | `x --init` | cwd `$A/repo` | 0 ok |

### jj

Page: `common/jj.md` (8 examples). Validated with nixpkgs `jujutsu` (jj 0.35.0).

Setup: Copy of the tree repo, `jj git init --colocate`; fixed identity, timestamps, randomness seed (`JJ_*`), no pager, `ui.editor=true`.

Overrides / notes:

- `{{revset}}` -> `main`, `{{revsets}}` -> `main|feature`, `{{revset1 revset2 ...}}` -> `main feature`, `{{operation}}` -> `@-`, `{{message}}` -> `vortex message`.
- 6, 7: `{{subcommand}}` -> `log`: the page's own subcommands modify the repo; these flags are for inspection.
- 1: jj 0.35 (the validation build) has no `--revision` option on `describe` (usage error); not checked whether the Gentoo version (0.42) has it.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `jj {{[desc\|describe]}} {{[-m\|--message]}} "{{message}}" {{[-r\|--revision]}} {{revsets}}` | `x describe --message "vortex message" --revision "main\|feature"` | cwd `$A/repo` | **2 FAIL** |
| 2 | `jj new {{revset}}` | `x new main` | cwd `$A/repo` | 0 ok |
| 3 | `jj new {{revset1 revset2 ...}}` | `x new main feature` | cwd `$A/repo` | 0 ok |
| 4 | `jj edit {{revset}}` | `x edit main` | cwd `$A/repo` | 0 ok |
| 5 | `jj undo` | `x undo` | cwd `$A/repo` | 0 ok |
| 6 | `jj --ignore-working-copy {{subcommand}}` | `x --ignore-working-copy log` | cwd `$A/repo` | 0 ok |
| 7 | `jj {{[--at-op\|--at-operation]}} {{operation}} {{subcommand}}` | `x --at-operation @- log` | cwd `$A/repo` | 0 ok |
| 8 | `jj help {{subcommand}}` | `x help describe` | cwd `$A/repo` | 0 ok |

### rustscan

Page: `common/rustscan.md` (8 examples). Validated with nixpkgs `rustscan nmap` (rustscan 2.3.0).

Setup: Starts the local HTTP server (one open port on 127.0.0.1); teardown stops it. rustscan runs nmap (against 127.0.0.1 only) when it is installed.

Variables in run.sh: `TMO=120`

Overrides / notes:

- Rule N: every address -> `127.0.0.1` (`127.0.0.1,localhost` for the list).
- `{{port1,port2,...}}` -> `$HTTP_PORT,22`; `{{start}}-{{end}}` -> `18000-18100`; batch size 1000, timeout 500.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `rustscan {{[-a\|--addresses]}} {{ip_or_hostname1,ip_or_hostname2,...}}` | `x --addresses 127.0.0.1,localhost` | cwd `$A` | 0 ok |
| 2 | `rustscan --top {{[-a\|--addresses]}} {{address}}` | `x --top --addresses 127.0.0.1` | cwd `$A` | 0 ok |
| 3 | `rustscan {{[-p\|--ports]}} {{port1,port2,...}} {{[-a\|--addresses]}} {{address}}` | `x --ports "$HTTP_PORT,22" --addresses 127.0.0.1` | cwd `$A` | 0 ok |
| 4 | `rustscan {{[-r\|--range]}} {{start}}-{{end}} {{[-a\|--addresses]}} {{address}}` | `x --range 18000-18100 --addresses 127.0.0.1` | cwd `$A` | 0 ok |
| 5 | `rustscan {{[-a\|--addresses]}} {{address}} -- -O {{[-sC\|--script=default]}}` | SKIPPED: nmap -O (OS detection) needs root | | |
| 6 | `rustscan {{[-b\|--batch-size]}} {{batch_size}} {{[-t\|--timeout]}} {{timeout}} {{[-a\|--addresses]}} {{address}}` | `x --batch-size 1000 --timeout 500 --addresses 127.0.0.1` | cwd `$A` | 0 ok |
| 7 | `rustscan --scan-order {{serial\|random}} {{[-a\|--addresses]}} {{address}}` | `x --scan-order serial --addresses 127.0.0.1` | cwd `$A` | 0 ok |
| 8 | `rustscan {{[-g\|--greppable]}} {{[-a\|--addresses]}} {{address}}` | `x --greppable --addresses 127.0.0.1` | cwd `$A` | 0 ok |

### hurl

Page: `common/hurl.md` (6 examples). Validated with nixpkgs `hurl` (hurl 7.1.0).

Setup: Starts the local HTTP server; writes `$A/requests.hurl` (7 entries: GETs with asserts, a capture, a JSON POST, a redirect, a 404), `$A/variables.env`, `$A/secrets.env`.

Variables in run.sh: `H=$A/requests.hurl`

Overrides / notes:

- `{{variable_name}}={{value}}` -> `user=vortex`, `{{secret_name}}={{value}}` -> `token=vortex-secret` (the file doesn't reference them: a reference would make example 1 fail).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `hurl {{path/to/file.hurl}}` | `x "$H"` | cwd `$A` | 0 ok |
| 2 | `hurl --variable {{variable_name}}={{value}} {{path/to/file.hurl}}` | `x --variable user=vortex "$H"` | cwd `$A` | 0 ok |
| 3 | `hurl --secret {{secret_name}}={{value}} {{path/to/file.hurl}}` | `x --secret token=vortex-secret "$H"` | cwd `$A` | 0 ok |
| 4 | `hurl --variables-file {{path/to/variables_file}} --secrets-file {{path/to/secrets_file}} {{path/to/file.hurl}}` | `x --variables-file "$A/variables.env" --secrets-file "$A/secrets.env" "$H"` | cwd `$A` | 0 ok |
| 5 | `hurl --from-entry 2 --to-entry 5 {{path/to/file.hurl}}` | `x --from-entry 2 --to-entry 5 "$H"` | cwd `$A` | 0 ok |
| 6 | `hurl --test --report-html {{path/to/output_directory}} {{path/to/file.hurl}}` | `x --test --report-html "$O/output_directory" "$H"` | cwd `$A` | 0 ok |

### xsv

Page: `common/xsv.md` (6 examples). Validated with nixpkgs `xsv (nixos-24.05; removed from current nixpkgs)` (xsv 0.13.0 (nixos-24.05)).

Setup: Nothing app-specific.

Variables in run.sh: `P=$F/csv/people.csv`, `C=$F/csv/cities.csv`

Overrides / notes:

- `{{column1,column2}}` -> `name,city`; join: `city` of people.csv with `Name` of cities.csv (`--no-case` matters: a third of the cities are lower case).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `xsv headers {{path/to/file.csv}}` | `x headers "$P"` | cwd `$A` | 0 ok |
| 2 | `xsv count {{path/to/file.csv}}` | `x count "$P"` | cwd `$A` | 0 ok |
| 3 | `xsv stats {{path/to/file.csv}} \| xsv table` | `x stats "$P" \| x table` | cwd `$A` | 0 ok |
| 4 | `xsv select {{column1,column2}} {{path/to/file.csv}}` | `x select name,city "$P"` | cwd `$A` | 0 ok |
| 5 | `xsv sample 10 {{path/to/file.csv}}` | `x sample 10 "$P"` | cwd `$A` | 0 ok |
| 6 | `xsv join --no-case {{column1}} {{path/to/file1.csv}} {{column2}} {{path/to/file2.csv}} \| xsv table` | `x join --no-case city "$P" Name "$C" \| x table` | cwd `$A` | 0 ok |

### bat

Page: `common/bat.md` (8 examples). Validated with nixpkgs `bat` (bat 0.26.1).

Setup: Nothing app-specific.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `bat {{path/to/file1 path/to/file2 ...}}` | `x "$F/tree/rust/iter/mod.rs" "$F/tree/linux/lib/sort.c"` | cwd `$F/tree` | 0 ok |
| 2 | `bat {{path/to/file1 path/to/file2 ...}} >{{path/to/target_file}}` | `x "$F/tree/rust/iter/mod.rs" "$F/tree/linux/lib/sort.c" >"$O/target_file"` | cwd `$F/tree` | 0 ok |
| 3 | `bat {{[-pp\|--style plain --pager never]}} {{path/to/file}}` | `x --style plain --pager never "$F/tree/docs/process.txt"` | cwd `$F/tree` | 0 ok |
| 4 | `bat {{[-H\|--highlight-line]}} {{10\|5:10\|:10\|10:\|10:+5}} {{path/to/file}}` | `x --highlight-line 10 "$F/tree/docs/process.txt"` | cwd `$F/tree` | 0 ok |
| 5 | `bat {{[-A\|--show-all]}} {{path/to/file}}` | `x --show-all "$F/tree/docs/process.txt"` | cwd `$F/tree` | 0 ok |
| 6 | `bat {{[-n\|--number]}} {{path/to/file}}` | `x --number "$F/tree/docs/process.txt"` | cwd `$F/tree` | 0 ok |
| 7 | `bat {{[-l\|--language]}} json {{path/to/file.json}}` | `x --language json "$F/json/data.json"` | cwd `$F/tree` | 0 ok |
| 8 | `bat {{[-L\|--list-languages]}}` | `x --list-languages` | cwd `$F/tree` | 0 ok |

### eza

Page: `common/eza.md` (8 examples). Validated with nixpkgs `eza` (eza 0.23.4).

Setup: Nothing app-specific; examples run in the tree.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `eza {{[-1\|--oneline]}}` | `x --oneline` | cwd `$F/tree` | 0 ok |
| 2 | `eza {{[-a\|--all]}}` | `x --all` | cwd `$F/tree` | 0 ok |
| 3 | `eza {{[-al\|--all --long]}}` | `x --all --long` | cwd `$F/tree` | 0 ok |
| 4 | `eza {{[-r\|--reverse]}} {{[-s\|--sort]}} {{size}}` | `x --reverse --sort size` | cwd `$F/tree` | 0 ok |
| 5 | `eza {{[-lT\|--long --tree]}} {{[-L\|--level]}} 3` | `x --long --tree --level 3` | cwd `$F/tree` | 0 ok |
| 6 | `eza {{[-l\|--long]}} {{[-s\|--sort]}} {{modified}}` | `x --long --sort modified` | cwd `$F/tree` | 0 ok |
| 7 | `eza {{[-lh\|--long --header]}} --icons --git` | `x --long --header --icons --git` | cwd `$F/tree` | 0 ok |
| 8 | `eza --git-ignore` | `x --git-ignore` | cwd `$F/tree` | 0 ok |

### fd

Page: `common/fd.md` (8 examples). Validated with nixpkgs `fd` (fd 10.3.0).

Setup: Nothing app-specific; examples run in the tree.

Overrides / notes:

- 3: `{{txt}}` is an example value: kept (the tree has `.txt` files).

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `fd "{{regex}}"` | `x "sort"` | cwd `$F/tree` | 0 ok |
| 2 | `fd "{{regex}}" {{path/to/directory}}` | `x "sort" "$F/tree"` | cwd `$F/tree` | 0 ok |
| 3 | `fd {{[-e\|--extension]}} {{txt}}` | `x --extension txt` | cwd `$F/tree` | 0 ok |
| 4 | `fd "{{regex}}" {{[-t\|--type]}} {{[d\|directory]}}` | `x "sort" --type directory` | cwd `$F/tree` | 0 ok |
| 5 | `fd "{{regex}}" {{[-HI\|--hidden --no-ignore]}}` | `x "sort" --hidden --no-ignore` | cwd `$F/tree` | 0 ok |
| 6 | `fd "{{regex}}" {{[-E\|--exclude]}} {{glob}}` | `x "sort" --exclude "*.c"` | cwd `$F/tree` | 0 ok |
| 7 | `fd "{{regex}}" {{[-x\|--exec]}} {{command}}` | `x "sort" --exec ls` | cwd `$F/tree` | 0 ok |
| 8 | `fd "{{regex}}" {{[-d\|--max-depth]}} 1` | `x "sort" --max-depth 1` | cwd `$F/tree` | 0 ok |

### lsd

Page: `common/lsd.md` (8 examples). Validated with nixpkgs `lsd` (lsd 1.2.0).

Setup: Nothing app-specific; examples run in the tree.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `lsd {{[-1\|--oneline]}}` | `x --oneline` | cwd `$F/tree` | 0 ok |
| 2 | `lsd {{[-a\|--all]}}` | `x --all` | cwd `$F/tree` | 0 ok |
| 3 | `lsd {{[-F\|--classify]}}` | `x --classify` | cwd `$F/tree` | 0 ok |
| 4 | `lsd {{[-lha\|--long --human-readable --all]}}` | `x --long --human-readable --all` | cwd `$F/tree` | 0 ok |
| 5 | `lsd {{[-lS\|--long --sizesort]}}` | `x --long --sizesort` | cwd `$F/tree` | 0 ok |
| 6 | `lsd {{[-ltr\|--long --timesort --reverse]}}` | `x --long --timesort --reverse` | cwd `$F/tree` | 0 ok |
| 7 | `lsd {{[-d\|--directory-only]}} {{*/}}` | `x --directory-only */` | cwd `$F/tree` | 0 ok |
| 8 | `lsd --tree {{[-d\|--directory-only]}}` | `x --tree --directory-only` | cwd `$F/tree` | 0 ok |

### rg

Page: `common/rg.md` (8 examples). Validated with nixpkgs `ripgrep` (ripgrep 15.1.0).

Setup: Nothing app-specific; examples run in the tree.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `rg {{pattern}}` | `x sort` | cwd `$F/tree` | 0 ok |
| 2 | `rg {{pattern}} {{path/to/file_or_directory}}` | `x sort "$F/tree/docs/process.txt"` | cwd `$F/tree` | 0 ok |
| 3 | `rg {{[-F\|--fixed-strings]}} -- {{string}}` | `x --fixed-strings -- "sort("` | cwd `$F/tree` | 0 ok |
| 4 | `rg {{[-.\|--hidden]}} --no-ignore {{pattern}}` | `x --hidden --no-ignore sort` | cwd `$F/tree` | 0 ok |
| 5 | `rg {{pattern}} {{[-g\|--glob]}} '{{filename_glob_pattern}}'` | `x sort --glob "*.c"` | cwd `$F/tree` | 0 ok |
| 6 | `rg --files \| rg {{[--passthru\|--passthrough]}} {{pattern}}` | `x --files \| x --passthru sort` | cwd `$F/tree` | 0 ok |
| 7 | `rg {{[-l\|--files-with-matches]}} {{pattern}}` | `x --files-with-matches sort` | cwd `$F/tree` | 0 ok |
| 8 | `rg {{[-v\|--invert-match]}} {{pattern}}` | `x --invert-match sort` | cwd `$F/tree` | 0 ok |

### dust

Page: `common/dust.md` (7 examples). Validated with nixpkgs `dust` (Dust 1.2.4).

Setup: Nothing app-specific; examples run in the tree.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `dust` | `x` | cwd `$F/tree` | 0 ok |
| 2 | `dust {{path/to/directory1 path/to/directory2 ...}}` | `x "$F/tree/rust" "$F/tree/linux"` | cwd `$F/tree` | 0 ok |
| 3 | `dust {{[-n\|--number-of-lines]}} 30` | `x --number-of-lines 30` | cwd `$F/tree` | 0 ok |
| 4 | `dust {{[-d\|--depth]}} 3` | `x --depth 3` | cwd `$F/tree` | 0 ok |
| 5 | `dust {{[-r\|--reverse]}}` | `x --reverse` | cwd `$F/tree` | 0 ok |
| 6 | `dust {{[-X\|--ignore-directory]}} {{path/to/file_or_directory}}` | `x --ignore-directory "$F/tree/docs/process.txt"` | cwd `$F/tree` | 0 ok |
| 7 | `dust {{[-b\|--no-percent-bars]}}` | `x --no-percent-bars` | cwd `$F/tree` | 0 ok |

### procs

Page: `common/procs.md` (6 examples). Validated with nixpkgs `procs` (procs 0.14.10).

Setup: Config = `procs --gen-config` with the pager disabled (procs runs `less` and ignores `$PAGER`).

Overrides / notes:

- `zsh`, `41`, `firefox` are the page's literal keywords: kept.

| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |
|---|---|---|---|---|
| 1 | `procs` | `x` | cwd `$A` | 0 ok |
| 2 | `procs --tree` | `x --tree` | cwd `$A` | 0 ok |
| 3 | `procs zsh` | `x zsh` | cwd `$A` | 0 ok |
| 4 | `procs {{--sorta\|--sortd}} cpu` | `x --sorta cpu` | cwd `$A` | 0 ok |
| 5 | `procs --or {{PID\|command\|user}} 41 firefox` | `x --or PID 41 firefox` | cwd `$A` | 0 ok |
| 6 | `procs --and 41 zsh` | `x --and 41 zsh` | cwd `$A` | 0 ok |
