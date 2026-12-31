#!/usr/bin/env python3
"""Fails when the upstream product's name survives in our words.

    scripts/check-product-name.py [--locales DIR] [--kotlin DIR]

The language table is merged from upstream's, so a key added later can carry
upstream's name in its value, and nothing else notices: the value is a valid
string, the build is green, and the phone shows another company's product to
the person holding it. That happened once already - 806 values across 26
locales - so this is the check that stops it happening twice.

Two things are looked at:

  - every value in every locale file, for the upstream name;
  - every string literal in the app's Kotlin, for the same, so the name cannot
    come back through a screen that hard-codes it instead of reading app.name.

An exception is a line in scripts/product-name-allow.txt:

    key<TAB>why it is allowed

Nothing is allowed today. A path or a URL is not an exception: if a value has
to name a folder, the folder is ours and the value says so.
"""
import argparse, json, pathlib, re, sys

UPSTREAM = "Concat"
PRODUCT_KEY = "app.name"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--locales", type=pathlib.Path, default=pathlib.Path("crates/concat/locales"))
    ap.add_argument("--kotlin", type=pathlib.Path, default=pathlib.Path("android-native/app/src/main/java"))
    ap.add_argument("--allow", type=pathlib.Path, default=pathlib.Path("scripts/product-name-allow.txt"))
    a = ap.parse_args()

    allowed = {}
    if a.allow.exists():
        for line in a.allow.read_text(encoding="utf-8").splitlines():
            if line.strip() and not line.startswith("#") and "\t" in line:
                key, why = line.split("\t", 1)
                allowed[key.strip()] = why.strip()

    problems, missing_product = [], []
    files = sorted(a.locales.glob("*.json"))
    for p in files:
        data = json.loads(p.read_text(encoding="utf-8"))
        if data.get(PRODUCT_KEY, "").strip() == "":
            missing_product.append(p.stem)
        for key, value in data.items():
            if not isinstance(value, str) or key in allowed:
                continue
            if UPSTREAM in value:
                problems.append(f"{p.stem}\t{key}\t{value[:110]}")

    literals = []
    if a.kotlin.is_dir():
        for p in sorted(a.kotlin.rglob("*.kt")):
            if "uniffi" in p.parts:
                continue
            for n, line in enumerate(p.read_text(encoding="utf-8").splitlines(), 1):
                if line.lstrip().startswith("//") or line.lstrip().startswith("*"):
                    continue
                if re.search(r'"' + UPSTREAM, line):
                    literals.append(f"{p.relative_to(a.kotlin)}\t{n}\t{line.strip()[:110]}")

    for name, rows in (("locale value", problems), ("kotlin literal", literals)):
        for row in rows:
            print(f"{name}: {row}")

    if missing_product:
        print(f"no {PRODUCT_KEY} in: {', '.join(missing_product)}")
    if problems or literals or missing_product:
        print(f"\nFAIL: {len(problems)} locale values, {len(literals)} kotlin literals, "
              f"{len(missing_product)} locales without {PRODUCT_KEY}")
        return 1
    print(f"ok: {len(files)} locales, no {UPSTREAM} in any value, {PRODUCT_KEY} present in all")
    return 0


sys.exit(main())
