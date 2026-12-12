#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Check the role-policy spot table against pinned official Unicode17 data.

The booleans are explicit product-policy test cases. This checks their category
and name provenance independently of the Rust category crate, not the policy.
Unicode data attribution/license: docs/unicode-data-LICENSE.txt.
"""
import argparse
import hashlib
import json
from pathlib import Path

SOURCE = "https://unicode.org/Public/17.0.0/ucd/UnicodeData.txt"
SHA256 = "2e1efc1dcb59c575eedf5ccae60f95229f706ee6d031835247d843c11d96470c"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ucd", type=Path, required=True)
    parser.add_argument("--vectors", type=Path, default=Path(__file__).resolve().parents[1] / "docs/track-role-unicode17-spot-checks.tsv")
    args = parser.parse_args()
    raw = args.ucd.read_bytes()
    if hashlib.sha256(raw).hexdigest() != SHA256:
        raise SystemExit("The Unicode17 source does not match the pinned bytes")
    records, ranges = {}, []
    first = None
    for line in raw.decode("utf-8").splitlines():
        fields = line.split(";")
        cp = int(fields[0], 16)
        records[cp] = fields
        if fields[1].endswith(", First>"):
            first = (cp, fields[2])
        elif fields[1].endswith(", Last>"):
            if first is None or first[1] != fields[2]:
                raise SystemExit("Invalid UnicodeData range")
            ranges.append((first[0], cp, fields[2]))
            first = None
    if first is not None:
        raise SystemExit("Unclosed UnicodeData range")
    checked = 0
    for line in args.vectors.read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 5 or fields[2] not in ("0", "1") or fields[3] not in ("0", "1"):
            raise SystemExit("Invalid spot-vector record")
        cp = int(fields[0], 16)
        if cp > 0x10ffff or 0xd800 <= cp <= 0xdfff:
            raise SystemExit("Spot-vector record is not a scalar")
        record = records.get(cp)
        category = record[2] if record else next((category for low, high, category in ranges if low <= cp <= high), "Cn")
        if fields[1] != category:
            raise SystemExit("Spot-vector category differs from official data: " + fields[0])
        if record is not None and fields[4] != record[1]:
            raise SystemExit("Spot-vector name differs from official data: " + fields[0])
        checked += 1
    if checked != 48:
        raise SystemExit("Expected48 independent category spot checks")
    print(json.dumps({"source": SOURCE, "sha256": SHA256, "category_spot_checks": checked, "policy_booleans": "explicit cases, not derived from the validator"}))


if __name__ == "__main__":
    main()
