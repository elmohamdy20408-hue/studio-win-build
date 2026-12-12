#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Regenerate the pinned Unicode17 role-label ignorable table.

Download the Unicode17 DerivedCoreProperties.txt from the source URL below,
then run this script with --ucd PATH --check. Without --check, --output is
required and receives the generated Rust file. The upstream byte hash is
pinned, so a different Unicode release or edited source is refused.
"""
import argparse
import hashlib
from pathlib import Path

SOURCE = "https://www.unicode.org/Public/17.0.0/ucd/DerivedCoreProperties.txt"
SHA256 = "24c7fed1195c482faaefd5c1e7eb821c5ee1fb6de07ecdbaa64b56a99da22c08"


def generate(path):
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != SHA256:
        raise ValueError("The Unicode17 source hash does not match the pinned data")
    ranges = []
    for line in raw.decode("utf-8").splitlines():
        fields = line.split("#", 1)[0].strip().split(";")
        if len(fields) != 2 or fields[1].strip() != "Default_Ignorable_Code_Point":
            continue
        bounds = fields[0].strip().split("..")
        ranges.append((int(bounds[0], 16), int(bounds[-1], 16)))
    assert len(ranges) == 27
    assert sum(end - start + 1 for start, end in ranges) == 4174
    header = (
        "// SPDX-License-Identifier: Unicode-3.0\n"
        "//! Unicode 17 Default_Ignorable_Code_Point ranges.\n"
        f"//! Generated from {SOURCE}\n"
        "//! See docs/unicode-data-LICENSE.txt. Do not infer this property from general categories.\n"
        "pub(super) fn default_ignorable(c: char) -> bool {\n"
        "    matches!(c as u32,\n"
    )
    terms = [f"        0x{start:X}" + (f"..=0x{end:X}" if end != start else "") for start, end in ranges]
    return header + " |\n".join(terms) + "\n    )\n}\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ucd", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    output = args.output or Path(__file__).resolve().parents[1] / "crates/concat-project/src/track_role_ignorables.rs"
    result = generate(args.ucd)
    if args.check:
        if output.read_text() != result:
            raise SystemExit("Generated table differs from the pinned Unicode17 source")
        print("Unicode17 table exact: 27 ranges, 4174 codepoints, pinned source hash")
    else:
        if args.output is None:
            parser.error("--output is required unless --check is used")
        output.write_text(result)


if __name__ == "__main__":
    main()
