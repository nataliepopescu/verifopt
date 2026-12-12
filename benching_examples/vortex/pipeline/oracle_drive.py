# gdb driver for oracle_run_tty.sh (Dec 10): runs the inferior to its exit_group and dumps
# the recorder table there (oracle/oracle_dump.py), like oracle_run.sh - but signals the
# workload sends (SIGINT / SIGTERM / SIGHUP / SIGPIPE: rule L's stop, timeouts) are passed on
# to the program, and the table is dumped at each such stop first, so a program the signal
# kills (no exit_group) still leaves the table as of the signal. Set before sourcing:
# vortex_args = [dump, binary, table, overflow, table_size], vortex_dumper = oracle_dump.py.
import sys

import gdb

stops = []


def on_stop(ev):
    stops.append(ev)


gdb.events.stop.connect(on_stop)


def dump():
    print("[drive] dump start", flush=True)
    sys.argv = ["dump"] + vortex_args  # noqa: F821 (set by the caller)
    gdb.execute(f"source {vortex_dumper}")  # noqa: F821
    print("[drive] dump done", flush=True)


def alive():
    inf = gdb.selected_inferior()
    return inf is not None and inf.pid > 0


# gdb starts the program in a process group of its own, which isn't the terminal's foreground
# group: a program that sets terminal modes or reads the tty would stop (SIGTTOU / SIGTTIN).
# At `main` the program joins gdb's own group instead - the one the workload's shell runs it
# in (the foreground group on the pty), as when it runs without gdb.
os_pgrp = __import__("os").getpgrp()
main_bp = gdb.Breakpoint("main", internal=True)
main_num = main_bp.number
print("[drive] run", flush=True)
gdb.execute(f"run {vortex_run}")  # noqa: F821
print("[drive] run returned", stops, flush=True)
while alive():
    ev = stops[-1] if stops else None
    if main_bp is not None and isinstance(ev, gdb.BreakpointEvent) and any(b.is_valid() and b.number == main_num for b in ev.breakpoints):
        main_bp.delete()
        main_bp = None
        try:
            r = gdb.parse_and_eval(f"(int)setpgid(0, {os_pgrp})")
            print(f"[drive] setpgid -> {int(r)}", flush=True)
        except Exception as e:  # noqa: BLE001
            print(f"[drive] setpgid failed: {e}", flush=True)
    elif isinstance(ev, gdb.SignalEvent):
        try:
            dump()
        except Exception as e:  # noqa: BLE001
            print(f"dump at signal failed: {e}", file=sys.stderr)
    elif ev is not None:
        # the exit_group catchpoint: the final table; the exit status is exit_group's argument
        # (continuing a multi-threaded process from here fails in gdb: "Couldn't get registers")
        try:
            dump()
        except Exception as e:  # noqa: BLE001
            print(f"dump at exit failed: {e}", file=sys.stderr)
        try:
            status = int(gdb.parse_and_eval("$rdi")) & 0xFF
        except Exception:  # noqa: BLE001
            status = 0
        try:
            gdb.execute("kill")
        except Exception:  # noqa: BLE001
            pass
        gdb.execute(f"quit {status}")
    print("[drive] stop", ev, flush=True)
    stops.clear()
    try:
        gdb.execute("continue")
    except gdb.error:
        break

code = gdb.convenience_variable("_exitcode")
if code is None:
    sig = gdb.convenience_variable("_exitsignal")
    code = 128 + int(sig) if sig is not None else 1
gdb.execute(f"quit {int(code)}")
