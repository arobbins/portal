import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPORT = ROOT / "target" / "coverage.json"
MINIMUM = {"all Rust code": 88.0, "actions": 89.0, "queries": 97.0}
SHOWN = 5


def group_of(relative):
    parts = relative.split("/")
    if "pages" in parts:
        return None
    if "actions" in parts[:-1] or parts[-1] == "actions.rs":
        return "actions"
    if parts[-1] == "queries.rs" or "queries" in parts[:-1]:
        return "queries"
    return None


def main():
    files = json.loads(REPORT.read_text())["data"][0]["files"]
    groups = {name: [] for name in MINIMUM}
    for file in files:
        relative = Path(file["filename"]).relative_to(ROOT).as_posix()
        lines = file["summary"]["lines"]
        entry = (lines["covered"], lines["count"], relative)
        groups["all Rust code"].append(entry)
        if group_of(relative):
            groups[group_of(relative)].append(entry)

    failed = False
    for name, entries in groups.items():
        covered = sum(entry[0] for entry in entries)
        count = sum(entry[1] for entry in entries)
        percent = 100 * covered / count if count else 100.0
        low = percent < MINIMUM[name]
        failed = failed or low
        print(f"{name}: {percent:.1f}% of {count} lines (minimum {MINIMUM[name]:.0f}%){' TOO LOW' if low else ''}")
        if low:
            worst = sorted(entries, key=lambda entry: entry[0] - entry[1])[:SHOWN]
            for covered, count, relative in worst:
                print(f"  {relative}: {count - covered} of {count} lines never run in a Rust test")
    if failed:
        print("Add Rust tests for the lines above; lower a minimum in scripts/coverage.py only with a reason.")
        sys.exit(1)


if __name__ == "__main__":
    main()
