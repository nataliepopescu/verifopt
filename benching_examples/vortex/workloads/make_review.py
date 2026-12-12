"""Writes REVIEW.md: the rules (fixed text below), then one section per app with a table of every
tldr example next to the command run.sh runs for it (parsed from run.sh: `ex N '...'` lines and
`# N SKIPPED: reason` comments), so the table can't drift from the scripts. Also checks that every
page example is either run or skipped, exactly once.
Usage: python3 -I make_review.py [VALIDATION_SUMMARY]   (e.g. validation_nixpkgs_20261208.txt)
VALIDATION_SUMMARY: output of a validation pass ("=== app", "VERSION ...", "[app] status: N RC ...")
whose results go into the per-app sections and the summary table."""
import os, re, shlex, sys

VARS = {}

HERE = os.path.dirname(os.path.abspath(__file__))
TLDR = os.path.expanduser("~/hack/verifopt-examples/tldr-pages/pages")

# app -> (tldr pages, nixpkgs attr used for validation, setup summary, per-app overrides)
APPS = {
 "hyperfine": (["common/hyperfine.md"], "hyperfine",
   "Copy of `c_project` (`$A/c`); every example runs there.",
   ["Timeout 240 s per example (benchmarks of a C build)."]),
 "sq": (["common/sq.md"], "sequoia-sq",
   "Generates a signer key in the app's own key store (`sq key generate --without-password`), exports "
   "its cert to `$A/signer.asc`, signs the generic text file detached (`$A/file.sig`) and cleartext "
   "(`$A/file.cleartext.asc`), writes `$A/password.txt`. Key generation is random (sq has no seed).",
   ["1, 2, 6: rule S - `--with-password` -> `--with-password-file`, decrypt gets `--password-file`, "
    "key generation `--without-password` (all would prompt).",
    "4, 5: `path/to/signer.asc`, `path/to/file.sig`, the cleartext-signed `path/to/file` are setup's files."]),
 "asciinema": (["common/asciinema.md"], "asciinema_3",
   "Starts the local HTTP server (`fixtures/www` on 127.0.0.1:$HTTP_PORT); teardown stops it.",
   ["2, 5, 8: rule K - the recorded/streamed shell gets `exit` typed after 2 s (5 s for stream).",
    "4: rule U - `https://asciinema.org/a/{{cast_id}}` -> the fixture cast served locally.",
    "5 and 6 are asciinema 2 syntax: 3.x requires a file for `record` and two files for `cat` "
    "(concatenation), so both fail with a usage error on 3.x."]),
 "binwalk": (["common/binwalk.md"], "binwalk",
   "Copies `fixtures/bin/firmware.bin` (padding + PNG + gzip + zip + tar) to `$A/firmware.bin`, "
   "since `-E -J` writes `<binary>.png` next to its input. Examples run in `$O`.",
   ["The page is written for binwalk 2 (Python): `--depth`, `--dd`, `--save`, `--signature`, "
    "`--opcodes` don't exist in binwalk 3.x (Rust), so 3-6 fail with a usage error."]),
 "sk": (["common/sk.md"], "skim",
   "Nothing app-specific.",
   ["Rule I: the interactive finder -> filter mode: no query -> `--filter \"\"`, `--query Q` -> "
    "`--filter Q`; `--multi` kept.",
    "3: without piped input sk lists the current directory with its default command (`find .`); "
    "stdin isn't a terminal here, so that list is piped in."]),
 "atuin": (["common/atuin.md"], "atuin",
   "Client config (`sync_address` = local server, no auto-sync, no update check) and a local "
   "`atuin server` (sqlite, 127.0.0.1:$ATUIN_PORT, open registration), started in the background; "
   "teardown stops it. `~/.bash_history` = `fixtures/history/bash_history` (120 entries).",
   ["1: runs in an interactive `bash -i` on the pty (the init script is for interactive shells).",
    "2-6: `ATUIN_SESSION` set to a fixed value - the variable example 1 would have put in the user's shell.",
    "4-6: rule U - the account lives on the local server.",
    "5: logging in \"on another machine\": the session file left by `register` is removed with `rm` first."]),
 "mcfly": (["common/mcfly.md"], "mcfly",
   "Nothing app-specific (history = `fixtures/history/bash_history`); `MCFLY_HISTORY`, `MCFLY_SESSION_ID` set.",
   ["4: old directory = the tree, new directory = `$O/new_directory` (mcfly only rewrites its database).",
    "5: `train` loops forever (developer tool) - rule L, SIGINT after 10 s."]),
 "nu": (["common/nu.md"], "nushell",
   "Nothing app-specific. `fixtures/nu/script.nu` reads the tree, the CSV and the JSON fixtures.",
   ["1: rule K - the REPL gets `exit` typed after 2 s."]),
 "starship": (["common/starship.md"], "starship",
   "Nothing app-specific; examples run in the tree (a git repo with Rust/Python files: git, rust, "
   "python modules apply). `STARSHIP_SHELL=bash`.",
   ["5: rule E (`EDITOR=true`); 6: rule E (browser stub prints the prefilled issue URL; nothing is sent)."]),
 "zoxide": (["common/zoxide.md"], "zoxide",
   "Database: `zoxide add` of every directory of the tree (sorted).",
   ["1, 2: the bare stand-ins `string`, `string1 string2` are filled like `{{pattern}}`: `sort`, `rust sort`."]),
 "mdbook": (["linux/mdbook.md"], "mdbook",
   "Copy of `fixtures/book` (`$A/book`).",
   ["1: \"current directory\" = a fresh empty `$O/here`; the init prompts read EOF -> defaults.",
    "4, 5: rule L - SIGINT after 8 s; `src/chapter_1.md` is touched after 3 s (rebuild on change). "
    "serve listens on localhost:3000."]),
 "gleam": (["common/gleam.md"], "gleam erlang nodejs rebar3",
   "`gleam new proj` in `$A` with dependencies pinned exactly (rule P); examples 2-8 run there. "
   "Needs Erlang (and Node.js for 4). Downloads the pinned hex packages.",
   ["4: `{{platform}}` -> `javascript`, `{{runtime}}` -> `nodejs`.",
    "5: `{{dependency_name}}` -> `gleam_json@3.1.0`."]),
 "uv": (["common/uv.md"], "uv",
   "Copy of `py_project` (`$A/proj`); `UV_PYTHON_DOWNLOADS=never` (system python3), "
   "`UV_EXCLUDE_NEWER=2026-11-01T00:00:00Z`. Downloads `six` and `uv_build` from PyPI.",
   ["1: \"current directory\" = a fresh empty `$O/here`.",
    "3, 4: `{{package}}` -> `six==1.17.0` / `six`."]),
 "bear": (["common/bear.md"], "bear",
   "Copy of `c_project` (`$A/c`).",
   ["`{{make}}` -> `make -B`: on an up-to-date tree `make` compiles nothing and there is nothing to record."]),
 "delta": (["common/delta.md"], "delta",
   "Nothing app-specific.",
   ["1-5 exit 1 when the files differ (like diff) - expected. "
    "candidates.tsv counts 9 examples for this package: it also counted `git-delta.md`, which is "
    "git-extras' `git delta`, not this program."]),
 "pixi": (["common/pixi.md"], "pixi",
   "Workspace `$A/proj/pixi.toml`: conda-forge, linux-64, `exclude-newer = 2026-11-01`, task `hello`. "
   "Downloads two small conda-forge packages.",
   ["2: `{{dependency1 dependency2 ...}}` -> `zlib==1.3.1 bzip2==1.0.8`.",
    "3: rule K - the shell gets `exit` typed after 2 s.",
    "5: `pixi task {{command}}` -> `list` (`task`'s own subcommand; none on the page)."]),
 "prek": (["common/prek.md"], "prek",
   "Copy of the tree repo (`$A/repo`) with a `.pre-commit-config.yaml`: prek `meta` hooks, a hook "
   "from a local git repository `$A/hookrepo` (tags v1.0.0, v1.1.0) and a `local` python hook; "
   "three files staged. No network: `auto-update` resolves the local repository.",
   ["prek >= 0.3 also has `repo: builtin` hooks (Rust implementations); not used because 0.2.x "
    "rejects the config (would make the validation build fail)."]),
 "py-spy": (["common/py-spy.md"], "py-spy",
   "Starts `python3 busy.py 0` (endless CPU loop; it allows any process to ptrace it, so no root "
   "is needed under `ptrace_scope=1`); teardown kills it.",
   ["`{{process_id}}` = that process; `python` -> `python3`.",
    "1, 2: the live view reads the terminal: stdin is the pty (`TTYIN=1`).",
    "1, 3: rule L - SIGINT after 5 s (record writes the SVG on SIGINT).",
    "2 occasionally exits 1 (`No child processes`) after profiling the whole run - a py-spy race "
    "when the child exits (1 of 4 validation runs)."]),
 "ruff": (["common/ruff-check.md", "common/ruff-format.md"], "ruff",
   "Copy of `py_project` (`$A/proj`; contains two Linux `scripts/*.py`, so the linter has findings). "
   "All examples run there.",
   ["Rule R: `ruff.md`'s two examples are `tldr ruff check` / `tldr ruff format`; the examples of those "
    "two pages run instead (check 1-7, format 8-10).",
    "3: rule L - `--watch`, a file touched after 2 s, SIGINT after 5 s.",
    "Exit 1 = violations found / files would be reformatted - expected."]),
 "rustup": (["common/rustup.md"], "rustup",
   "`RUSTUP_HOME`, `CARGO_HOME` in `$A`; `rustup set profile minimal`, auto-self-update off; copy of "
   "`rust_project` (`$A/proj`, no dependencies), where the examples run. Example 1 downloads the "
   "minimal nightly (~110 MB).",
   ["`nightly` -> `nightly-2026-11-01` (rule P); `{{toolchain}}` -> the same.",
    "7: fails - the minimal profile has no `rust-docs` (needs a decision, see the report)."]),
 "sccache": (["common/sccache.md"], "sccache",
   "Nothing app-specific; `SCCACHE_DIR` in `$A`, server port 18226 (never the user's server); "
   "teardown stops the server.",
   ["3: rule L - the foreground server runs until stopped: SIGINT after 5 s."]),
 "watchman": (["common/watchman.md"], "watchman",
   "`WATCHMAN_CONFIG_FILE=$A/watchman.json` (accepts a niced daemon); teardown shuts the daemon down.",
   ["Every call names the daemon's socket, state, log and pid files in `$A/state` (`$WMO`).",
    "2: `'{{pattern}}'` is a filename glob here -> the generic glob `*.c`; `{{command}}` -> `ls`.",
    "Page order is kept: 6, 7 run after `watch-del-all`."]),
 "git-cliff": (["common/git-cliff.md"], "git-cliff",
   "Copy of the tree repo (`$A/repo`, conventional commits, tags v0.1.0, v0.2.0, unreleased commits).",
   ["`git cliff` runs the `git-cliff` binary directly (what git would exec).",
    "3: the description's prerequisite (check out a tag) is done with git, then undone."]),
 "jj": (["common/jj.md"], "jujutsu",
   "Copy of the tree repo, `jj git init --colocate`; fixed identity, timestamps, randomness seed "
   "(`JJ_*`), no pager, `ui.editor=true`.",
   ["`{{revset}}` -> `main`, `{{revsets}}` -> `main|feature`, `{{revset1 revset2 ...}}` -> "
    "`main feature`, `{{operation}}` -> `@-`, `{{message}}` -> `vortex message`.",
    "6, 7: `{{subcommand}}` -> `log`: the page's own subcommands modify the repo; these flags are for inspection.",
    "1: jj 0.35 (the validation build) has no `--revision` option on `describe` (usage error); "
    "not checked whether the Gentoo version (0.42) has it."]),
 "rustscan": (["common/rustscan.md"], "rustscan nmap",
   "Starts the local HTTP server (one open port on 127.0.0.1); teardown stops it. rustscan runs nmap "
   "(against 127.0.0.1 only) when it is installed.",
   ["Rule N: every address -> `127.0.0.1` (`127.0.0.1,localhost` for the list).",
    "`{{port1,port2,...}}` -> `$HTTP_PORT,22`; `{{start}}-{{end}}` -> `18000-18100`; batch size 1000, timeout 500."]),
 "hurl": (["common/hurl.md"], "hurl",
   "Starts the local HTTP server; writes `$A/requests.hurl` (7 entries: GETs with asserts, a capture, "
   "a JSON POST, a redirect, a 404), `$A/variables.env`, `$A/secrets.env`.",
   ["`{{variable_name}}={{value}}` -> `user=vortex`, `{{secret_name}}={{value}}` -> `token=vortex-secret` "
    "(the file doesn't reference them: a reference would make example 1 fail)."]),
 "xsv": (["common/xsv.md"], "xsv (nixos-24.05; removed from current nixpkgs)",
   "Nothing app-specific.",
   ["`{{column1,column2}}` -> `name,city`; join: `city` of people.csv with `Name` of cities.csv "
    "(`--no-case` matters: a third of the cities are lower case)."]),
 "bat": (["common/bat.md"], "bat", "Nothing app-specific.", []),
 "eza": (["common/eza.md"], "eza", "Nothing app-specific; examples run in the tree.", []),
 "fd": (["common/fd.md"], "fd", "Nothing app-specific; examples run in the tree.",
   ["3: `{{txt}}` is an example value: kept (the tree has `.txt` files)."]),
 "lsd": (["common/lsd.md"], "lsd", "Nothing app-specific; examples run in the tree.", []),
 "rg": (["common/rg.md"], "ripgrep", "Nothing app-specific; examples run in the tree.", []),
 "dust": (["common/dust.md"], "dust", "Nothing app-specific; examples run in the tree.", []),
 "procs": (["common/procs.md"], "procs",
   "Config = `procs --gen-config` with the pager disabled (procs runs `less` and ignores `$PAGER`).",
   ["`zsh`, `41`, `firefox` are the page's literal keywords: kept."]),
}
ORDER = ["hyperfine", "sq", "asciinema", "binwalk", "sk", "atuin", "mcfly", "nu", "starship", "zoxide",
         "mdbook", "gleam", "uv", "bear", "delta", "pixi", "prek", "py-spy", "ruff", "rustup", "sccache",
         "watchman", "git-cliff", "jj", "rustscan", "hurl", "xsv", "bat", "eza", "fd", "lsd", "rg", "dust",
         "procs"]
# exit codes that are the program's normal answer, not a failure: rc 124 of rule-L examples is
# added automatically (SIG=INT); these are the "found something" codes
EXPECTED = {"delta": {n: {1} for n in range(1, 6)},
            "ruff": {1: {1}, 2: {1}, 4: {1}, 5: {1}, 6: {1}, 9: {1}, 10: {1}}}


def page_examples(rel):
    ex, desc = [], None
    for line in open(os.path.join(TLDR, rel), encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("- "):
            desc = line[2:].rstrip(":")
        elif line.startswith("`") and desc is not None:
            ex.append((desc, line.strip("`")))
            desc = None
    return ex


def parse_run(app):
    """-> {n: (command, env-prefix dict, cwd)} and {n: skip reason}"""
    runs, skips, cwd = {}, {}, "$A"
    global VARS
    VARS = {}
    for raw in open(os.path.join(HERE, app, "run.sh"), encoding="utf-8"):
        line = raw.strip()
        m = re.match(r"#\s*(\d+) SKIPPED:\s*(.*)", line)
        if m:
            skips[int(m.group(1))] = m.group(2)
            continue
        if line.startswith("#") or not line:
            continue
        toks = shlex.split(line, comments=True)
        if toks and (toks[0] == "export" or all(re.match(r"^[A-Za-z_0-9]+=", t) for t in toks)):
            for t in toks[1:] if toks[0] == "export" else toks:
                if t.startswith("CWD="):
                    cwd = t[4:]
                elif "=" in t:
                    k, v = t.split("=", 1)
                    VARS[k] = v
            continue
        env = {}
        while toks and re.match(r"^[A-Z_]+=", toks[0]):
            k, v = toks.pop(0).split("=", 1)
            env[k] = v
        if len(toks) >= 3 and toks[0] == "ex":
            runs[int(toks[1])] = (toks[2], env, env.pop("CWD", cwd))
    return runs, skips


def parse_validation(path):
    res, app = {}, None
    if not path:
        return res
    for line in open(path, encoding="utf-8", errors="replace"):
        line = line.strip()
        if line.startswith("=== "):
            app = line[4:]
            res[app] = {"version": "", "status": {}}
        elif line.startswith("VERSION") and app:
            res[app]["version"] = line[8:].strip()
        else:
            m = re.match(r"\[(\S+)\] status: (.*)", line)
            if m and m.group(1) in res:
                v = m.group(2).split()
                res[m.group(1)]["status"] = {int(v[i]): int(v[i + 1]) for i in range(0, len(v) - 1, 2)}
    return res


def md(s):
    return s.replace("|", "\\|")


def main():
    val = parse_validation(sys.argv[1] if len(sys.argv) > 1 else None)
    out, summary, problems = [], [], []
    for app in ORDER:
        pages, attr, setup, overrides = APPS[app]
        exs = [e for p in pages for e in page_examples(p)]
        runs, skips = parse_run(app)
        for n in range(1, len(exs) + 1):
            if (n in runs) == (n in skips):
                problems.append(f"{app} #{n}: {'both run and skipped' if n in runs else 'neither run nor skipped'}")
        extra = set(runs) | set(skips) - set(range(1, len(exs) + 1))
        if extra - set(range(1, len(exs) + 1)):
            problems.append(f"{app}: examples {sorted(extra)} not on the page")
        v = val.get(app)
        out.append(f"\n### {app}\n")
        out.append(f"Page: {', '.join('`' + p + '`' for p in pages)} ({len(exs)} examples). "
                   f"Validated with nixpkgs `{attr}`" + (f" ({v['version']})." if v else "."))
        out.append(f"\nSetup: {setup}\n")
        if VARS:
            out.append("Variables in run.sh: " + ", ".join(f"`{k}={md(v)}`" for k, v in VARS.items()) + "\n")
        if overrides:
            out.append("Overrides / notes:\n")
            out += [f"- {o}" for o in overrides]
            out.append("")
        out.append("| # | tldr example | run as (`x` = the program) | cwd / options | validation rc |")
        out.append("|---|---|---|---|---|")
        ok = fail = 0
        for n, (desc, cmd) in enumerate(exs, 1):
            if n in skips:
                out.append(f"| {n} | `{md(cmd)}` | SKIPPED: {md(skips[n])} | | |")
                continue
            run, env, cwd = runs[n]
            opts = [f"cwd `{cwd}`"] + [f"{k}={v}" for k, v in env.items()]
            rc = v["status"].get(n) if v else None
            exp = set(EXPECTED.get(app, {}).get(n, set()))
            if env.get("SIG") == "INT":
                exp |= {124}
            if rc is None:
                verdict = ""
            elif rc == 0 or rc in exp:
                verdict = f"{rc} ok" if rc == 0 else f"{rc} ok (expected)"
                ok += 1
            else:
                verdict = f"**{rc} FAIL**"
                fail += 1
            out.append(f"| {n} | `{md(cmd)}` | `{md(run)}` | {md(', '.join(opts))} | {verdict} |")
        summary.append((app, len(exs), len(runs), len(skips), ok, fail, v["version"] if v else "-"))
    lines = [PREAMBLE]
    lines.append("\n## Summary\n")
    lines.append("Validation: one pass of setup + run + teardown per app with the nixpkgs build "
                 "(versions differ from Gentoo's), `WRAP` empty. ok = rc 0 or the program's expected "
                 "answer (rule L's 124, delta/ruff's 1); FAIL = anything else. "
                 "None of the 8 failures is a fixture problem: asciinema 5, 6 and binwalk 3-6 use options "
                 "of the programs' previous major versions; jj 1 an option the validation build lacks; "
                 "rustup 7 needs the `rust-docs` component the minimal profile leaves out.\n")
    lines.append("| app | tldr examples | run | skipped | validated ok | failed | validated version |")
    lines.append("|---|---|---|---|---|---|---|")
    tot = [0] * 5
    for a, e, r, s, o, f, ver in summary:
        lines.append(f"| {a} | {e} | {r} | {s} | {o} | {f} | {md(ver)} |")
        for i, x in enumerate((e, r, s, o, f)):
            tot[i] += x
    lines.append(f"| **total** | {tot[0]} | {tot[1]} | {tot[2]} | {tot[3]} | {tot[4]} | |")
    lines.append("\n## Apps\n")
    lines += out
    open(os.path.join(HERE, "REVIEW.md"), "w", encoding="utf-8").write("\n".join(lines) + "\n")
    for p in problems:
        print("PROBLEM:", p)
    print("wrote REVIEW.md")


PREAMBLE = open(os.path.join(HERE, "make_review_rules.md"), encoding="utf-8").read().rstrip()

if __name__ == "__main__":
    main()
