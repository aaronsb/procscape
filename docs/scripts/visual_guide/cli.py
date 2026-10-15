"""The command line: which sheets to draw, where they go, and --check."""

import argparse
import sys
from pathlib import Path

from . import drift, prose, values
from .memory_sheets import sheet_legend, sheet_marks, sheet_towers
from .bus_sheets import sheet_buses, sheet_direction, sheet_trunks
from .adr_sheets import sheet_terminals as sheet_adr_303
from .camera_sheet import sheet_camera as sheet_adr_312
from .control_panel_sheet import sheet_control_panel as sheet_adr_310
from .strata_sheet import sheet_strata
from .inspector_sheet import sheet_inspector
from .slots_sheet import sheet_slots
from .ghosts_sheet import sheet_ghosts
from .routing_sheet import sheet_routing
from .terminal_sheets import sheet_terminals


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
    "terminals": sheet_terminals,
    "strata": sheet_strata,
    "inspector": sheet_inspector,
}
OTHER_SHEETS = {
    "adr-303": sheet_adr_303,
    "adr-310": sheet_adr_310,
    "adr-311": sheet_slots,
    "adr-312": sheet_adr_312,
    "adr-313": sheet_ghosts,
    "adr-314": sheet_routing,
}
EVERY = {**GUIDE_SHEETS, **OTHER_SHEETS}


def destination(name):
    if name == "adr-303":
        return ADR_DIR / "ADR-303-terminals.svg"
    if name == "adr-310":
        return ADR_DIR / "ADR-310-control-panel.svg"
    if name == "adr-311":
        return ADR_DIR / "ADR-311-panel-slots.svg"
    if name == "adr-312":
        return ADR_DIR / "ADR-312-camera-sequencing.svg"
    if name == "adr-313":
        return ADR_DIR / "ADR-313-ghosts.svg"
    if name == "adr-314":
        return ADR_DIR / "ADR-314-routing.svg"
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
        epilog="With no SHEET, every guide sheet; adr-303, adr-310, adr-311, adr-312, adr-313 and adr-314 "
               "(concept sheets) only when named.")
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
