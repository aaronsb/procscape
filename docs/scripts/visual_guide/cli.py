"""The command line: which sheets to draw, where they go, and --check."""

import argparse
import sys
from pathlib import Path

from . import drift, prose, values
from .memory_sheets import sheet_legend, sheet_marks, sheet_towers
from .bus_sheets import sheet_buses, sheet_direction, sheet_trunks
from .adr_sheets import sheet_terminals
from .strata_sheets import sheet_strata
from .inspector_sheet import sheet_inspector
from .catalog_sky import sheet_groups, sheet_networks, sheet_sky
from .catalog_deep import sheet_devices, sheet_firmware, sheet_machine, sheet_storage


ROOT = Path(__file__).resolve().parents[3]
ENTRY = "docs/scripts/visual-guide"
GUIDE = ROOT / "docs" / "guide" / "visual-guide.md"
GUIDE_DIR = ROOT / "docs" / "guide" / "figures"
ADR_DIR = ROOT / "docs" / "architecture" / "viewer" / "figures"
GUIDE_SHEETS = {
    "towers": sheet_towers,
    "marks": sheet_marks,
    "buses": sheet_buses,
    "trunks": sheet_trunks,
    "direction": sheet_direction,
    "legend": sheet_legend,
}
# Sheets drawn for decision records, each with the file it is written to.
OTHER_SHEETS = {
    "terminals": (sheet_terminals, "ADR-303-terminals.svg"),
    "strata": (sheet_strata, "ADR-304-strata.svg"),
    "sky": (sheet_sky, "ADR-305-sky.svg"),
    "networks": (sheet_networks, "ADR-305-networks.svg"),
    "groups": (sheet_groups, "ADR-305-groups.svg"),
    "devices": (sheet_devices, "ADR-305-devices.svg"),
    "machine": (sheet_machine, "ADR-305-machine.svg"),
    "storage": (sheet_storage, "ADR-305-storage.svg"),
    "firmware": (sheet_firmware, "ADR-305-firmware.svg"),
    "inspector": (sheet_inspector, "ADR-307-inspector.svg"),
}
EVERY = {**GUIDE_SHEETS, **{name: draw for name, (draw, _) in OTHER_SHEETS.items()}}


def destination(name):
    if name in OTHER_SHEETS:
        return ADR_DIR / OTHER_SHEETS[name][1]
    return GUIDE_DIR / f"{name}.svg"


def check(names):
    """Every problem --check finds: stale sheets, drifted values, and prose numbers."""
    problems = []
    for name in names:
        path = destination(name)
        text = EVERY[name]().render()
        if not path.exists() or path.read_text(encoding="utf-8") != text:
            problems.append(f"stale: {path.relative_to(ROOT)} (run {ENTRY} {name})")
    problems += [f"drift: {p}" for p in drift.check(values, Path(values.__file__), ROOT / "crates")]
    problems += [f"prose: {p}" for p in prose.check(GUIDE)]
    return problems


def main():
    parser = argparse.ArgumentParser(
        prog=ENTRY, description="Draw the visual guide's sheets as SVG.",
        epilog="With no SHEET, every guide sheet; a decision record's sheet only when named.")
    parser.add_argument("sheets", nargs="*", metavar="SHEET", help=", ".join(EVERY))
    parser.add_argument("--check", action="store_true",
                        help="draw in memory and exit 1 on a stale sheet, a drifted value or a stale number "
                             "in the guide")
    args = parser.parse_args()
    unknown = [n for n in args.sheets if n not in EVERY]
    if unknown:
        parser.error(f"no such sheet: {', '.join(unknown)} (choose from {', '.join(EVERY)})")
    if args.check:
        names = args.sheets or [*GUIDE_SHEETS, *(n for n in OTHER_SHEETS if destination(n).exists())]
        problems = check(names)
        for p in problems:
            print(p, file=sys.stderr)
        return 1 if problems else 0
    for name in args.sheets or GUIDE_SHEETS:
        path = destination(name)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(EVERY[name]().render(), encoding="utf-8")
        print(path.relative_to(ROOT))
    return 0
