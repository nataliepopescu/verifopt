#!/usr/bin/env bash
# Detector test: scans tests/fixture-0.1.0 (one example of each pattern and a
# near miss) and checks the findings. Usage: tests/run_fixture.sh [SCANNER]
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
SCAN=${1:-$HERE/../scan/target/release/dispatch-scan}
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
(cd "$HERE" && tar czf "$T/fixture-0.1.0.crate" fixture-0.1.0)
"$SCAN" "$T/out" "$T/fixture-0.1.0.crate"
python3 - "$T/out/fixture-0.1.0.jsonl" <<'EOF'
import json, sys
rows = [json.loads(l) for l in open(sys.argv[1])]
def has(kind, **kw):
    return any(r["kind"] == kind and all(r.get(k) == v for k, v in kw.items()) for r in rows)
checks = [
    ("manual enum dispatch", has("enum_dispatch_manual", enum="AnyShape", trait="Shape", methods=2)),
    ("near miss is partial, not manual", has("enum_dispatch_partial", enum="Mixed") and not has("enum_dispatch_manual", enum="Mixed")),
    ("#[enum_dispatch]", has("dispatch_macro", macro="enum_dispatch")),
    ("tock-style data-pointer vtable", has("handrolled_vtable", struct="DynDefCallRef", variant="data_ptr", ffi=False)),
    ("fn table", has("handrolled_vtable", struct="Ops", variant="fn_table")),
    ("static fn-pointer table", has("fnptr_table", name="HANDLERS")),
    ("Vec<Box<dyn Shape>> field", has("dyn", wrapper="Box", outer="Vec", pos="field", traits=["Shape"])),
    ("&dyn Fn field", has("dyn", wrapper="&", pos="field", fn_trait=True)),
    ("&dyn Shape param", has("dyn", wrapper="&", pos="param", traits=["Shape"])),
    ("dyn Any + downcast_ref", has("downcast", call="dyn Any") and has("downcast", call="downcast_ref")),
    ("generic bound", has("bound", trait="Shape", form="type_param")),
    ("impl Trait", has("bound", trait="Shape", form="impl_trait")),
    ("intent comment", has("intent_comment", match="dynamic dispatch")),
    ("#![no_std] seen", any(r["kind"] == "summary" and r["no_std_attr"] for r in rows)),
]
bad = [n for n, ok in checks if not ok]
for n, ok in checks:
    print(("ok   " if ok else "FAIL ") + n)
sys.exit(1 if bad else 0)
EOF
