"""Run a command on a pseudo-terminal, as if a user ran it in a terminal emulator (rule T).
Usage: python3 -I pty_run.py LOG KEYS DELAY -- CMD...
  LOG    file receiving everything the command writes to the terminal
  KEYS   keystrokes typed once, DELAY seconds after the start ('' = none; printf %b escapes
         already expanded by the caller)
The terminal is 120x40 and answers the two queries every terminal emulator answers (cursor
position, device attributes), so line editors don't wait for a reply that never comes and
colour/theme probes (which use device attributes as their sentinel) end at once. Nothing else is
emulated. Exit status: the command's (128+N if killed by signal N). Ends when the command
exits (output still pending is drained for up to 0.5 s; background processes that keep the
terminal open don't hold it up)."""
import fcntl, os, pty, re, select, struct, sys, termios, time

log_path, keys, delay = sys.argv[1], sys.argv[2].encode(), float(sys.argv[3])
assert sys.argv[4] == "--"
cmd = sys.argv[5:]
ROWS, COLS = 40, 120

pid, fd = pty.fork()
if pid == 0:
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
    os.execvp(cmd[0], cmd)

REPLIES = [
    (re.compile(rb"\x1b\[6n"), lambda m: b"\x1b[1;1R"),                  # cursor position
    (re.compile(rb"\x1b\[0?c"), lambda m: b"\x1b[?62;22c"),               # primary DA
    (re.compile(rb"\x1b\[>0?c"), lambda m: b"\x1b[>1;10;0c"),             # secondary DA
]

start, sent, status, tail = time.monotonic(), not keys, None, b""
drain_until = None
with open(log_path, "wb") as log:
    while True:
        now = time.monotonic()
        if not sent and now - start >= delay:
            os.write(fd, keys)
            sent = True
        if status is None:
            wpid, st = os.waitpid(pid, os.WNOHANG)
            if wpid:
                status = os.waitstatus_to_exitcode(st)
                drain_until = now + 0.5
        if drain_until is not None and now >= drain_until:
            break
        r, _, _ = select.select([fd], [], [], 0.05)
        if not r:
            continue
        try:
            data = os.read(fd, 65536)
        except OSError:
            data = b""
        if not data:
            if status is None:
                _, st = os.waitpid(pid, 0)
                status = os.waitstatus_to_exitcode(st)
            break
        log.write(data)
        buf = tail + data
        for rx, reply in REPLIES:
            for m in rx.finditer(buf):
                if m.end() > len(tail):          # not already answered in the previous chunk
                    os.write(fd, reply(m))
        tail = buf[-32:]
os.close(fd)
sys.exit(128 - status if status < 0 else status)
