# ripgrep workloads, sourced by the oracle and check scripts.
#   rgw CMD...   runs every workload with CMD... in front (the rg binary, or a
#                wrapper such as oracle_run.sh DUMP_DIR BIN): the 12 timed
#                searches, the 7 Linux ones (Dec 7), then rg_cmp.sh's 22 commands (from crates/).
# RG_CORPUS: one 129 MB file, every tracked .rs of ~/hack/rust concatenated
# (data/rg_rust_all.txt); RG_WALK: the walk searches' directory, a frozen copy of
# ~/hack/rust at b5655abaf31 with its checked-out submodules (data/rust_walk_b5655abaf31,
# a git repo so .gitignore files apply; the live checkout changed between sessions);
# RG_LINUX_CORPUS: kernel/, mm/ and fs/ .c/.h of Linux 6.6 concatenated (60 MB,
# data/rg_linux_core.txt); RG_LINUX_WALK: the Linux 6.6 release tree (data/linux_walk_v6.6,
# 81,694 files, a git repo so .gitignore files apply; see its .README).
# RG_SRC: the ripgrep checkout (its crates/ for the rg_cmp.sh commands).
RG_CORPUS=${RG_CORPUS:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/data/rg_rust_all.txt}
RG_WALK=${RG_WALK:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/data/rust_walk_b5655abaf31}
RG_LINUX_CORPUS=${RG_LINUX_CORPUS:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/data/rg_linux_core.txt}
RG_LINUX_WALK=${RG_LINUX_WALK:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/data/linux_walk_v6.6}
RG_SRC=${RG_SRC:-$HOME/hack/verifopt-examples/ripgrep}
rgw() {
  local F=$RG_CORPUS C=$RG_WALK LF=$RG_LINUX_CORPUS LC=$RG_LINUX_WALK
  "$@" -j1 -c '\w+_\w+\(' $F; "$@" -j1 -c '[A-Z][a-z]+[A-Z][a-z]+' $F; "$@" -j1 -c -i 'unwrap|expect|panic|todo|unimplemented' $F
  "$@" -j1 -n -w -e fn -e impl -e struct -e enum -e trait $F; "$@" -j1 -C2 'fn new' $F; "$@" -j1 -r X 'let mut' $F
  "$@" -j1 --json unsafe $F; "$@" -j1 -c -v e $F; "$@" -j1 -c '\p{Lu}\p{Ll}+\s+\p{Ll}+' $F
  "$@" -n 'fn \w+\(' $C; "$@" -i -c unsafe $C; "$@" --files $C
  "$@" -j1 -c '\w+_\w+\(' $LF; "$@" -j1 -c 'struct \w+ \{' $LF; "$@" -j1 -c -i 'kmalloc|kfree|spin_lock|mutex_lock|printk' $LF
  "$@" -j1 -n -w -e static -e return -e struct -e goto $LF
  "$@" -j1 -n 'static \w+ \w+\(' $LC; "$@" -j1 -i -c error $LC; "$@" -j1 --files $LC
  ( cd $RG_SRC/crates; exec </dev/null
    "$@" fn core; "$@" -n 'fn main' --sort path; "$@" -i flag --sort path .; "$@" -c impl --sort path .; "$@" -l Display --sort path
    "$@" -w -e Sink -e Searcher --sort path .; "$@" -C 2 unsafe --sort path searcher; "$@" --files --sort path; "$@" --files --sort path -g '*.toml'
    "$@" --type-list; "$@" -t rust -c 'pub fn' --sort path; "$@" --json 'fn new' matcher; "$@" --stats -q impl printer; "$@" -F '(' --sort path globset
    "$@" -P 'fn\s+\w+' -c --sort path pcre2; "$@" nonexistent_pattern_xyz; "$@" fn /no/such/path; "$@" '('; "$@" -g '[' fn; "$@" --sort bogus fn
    "$@" -U 'fn\n' -c --sort path regex; "$@" --no-config -o 'u[0-9]+' --sort path core )
}
# output of rgw, normalized for comparing builds: --json timings and --stats
# seconds dropped, lines sorted (the walk searches are unsorted)
rg_norm() { sed -E 's/"(elapsed|human|nanos)":[^,}]*//g' | grep -v " seconds " | sort; }
