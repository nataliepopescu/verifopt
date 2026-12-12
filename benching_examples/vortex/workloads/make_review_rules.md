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
