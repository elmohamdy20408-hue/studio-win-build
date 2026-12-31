#!/usr/bin/env python3
"""Add the keys our language table is missing from upstream's, keeping every
value we already have. Data only: no code, no layout, no words changed.

    locale-merge.py --upstream DIR --ours DIR [--apply]

--upstream is a checkout's src/crates/concat/locales, --ours ours. Prints, per
locale, how many keys it would add and how many existing values differ.
"""
import argparse, json, pathlib, sys

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--upstream", required=True, type=pathlib.Path)
    ap.add_argument("--ours", required=True, type=pathlib.Path)
    ap.add_argument("--apply", action="store_true")
    a = ap.parse_args()

    total_added = total_diff = 0
    for ours in sorted(a.ours.glob("*.json")):
        theirs = a.upstream / ours.name
        if not theirs.exists():
            print(f"{ours.stem}: no upstream file, left alone")
            continue
        f = json.loads(ours.read_text(encoding="utf-8"))
        g = json.loads(theirs.read_text(encoding="utf-8"))
        added = {k: v for k, v in g.items() if k != "_" and k not in f}
        differ = [k for k in f if k != "_" and k in g and g[k] != f[k]]
        total_added += len(added); total_diff += len(differ)
        print(f"{ours.stem}: +{len(added)} keys, {len(differ)} values differ (kept ours)")
        if a.apply and added:
            body = {**({"_": f["_"]} if "_" in f else {}),
                    **{k: f[k] for k in sorted(k for k in f if k != "_")},
                    **{k: added[k] for k in sorted(added)}}
            ours.write_text(json.dumps(body, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"total: +{total_added} entries, {total_diff} existing values left as they are")
    return 0

sys.exit(main())
