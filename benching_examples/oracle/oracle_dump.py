# gdb script for oracle_run.sh: at the process's exit_group, reads the
# recorder table out of the inferior's memory. sys.argv = [_, out_json,
# binary, table static address, overflow static address, table size] (static = as in the
# binary; the runtime address adds the load base, for a PIE binary the start
# of its first mapping).
import json
import struct
import sys

import gdb

ENTRY = 16  # site: u32, count: u32, target: usize

out, binary, table_static, overflow_static = sys.argv[1], sys.argv[2], int(sys.argv[3], 16), int(sys.argv[4], 16)
ENTRIES = int(sys.argv[5], 16) // ENTRY  # the table's size in the binary

base = 0
mappings = gdb.execute("info proc mappings", to_string=True)
for line in mappings.splitlines():
    parts = line.split()
    # Start Addr  End Addr  Size  Offset  [Perms]  objfile
    if len(parts) >= 5 and parts[-1] == binary:
        base = int(parts[0], 16)
        break
# A non-PIE binary's static addresses are its runtime addresses.
elf_type = open(binary, "rb").read(18)[16]
if elf_type == 2:  # ET_EXEC
    base = 0

inf = gdb.selected_inferior()
raw = bytes(inf.read_memory(base + table_static, ENTRIES * ENTRY))
entries = []
for i in range(ENTRIES):
    site, count, target = struct.unpack_from("<IIQ", raw, i * ENTRY)
    if site:
        entries.append([site, count, target])
overflow = 0
if overflow_static:
    overflow = struct.unpack("<I", bytes(inf.read_memory(base + overflow_static, 4)))[0]
json.dump({"binary": binary, "base": base, "overflow": overflow, "entries": entries}, open(out, "w"))
