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
from .strata_sheets import sheet_strata as sheet_adr_304
from .catalog_sky import sheet_groups, sheet_networks, sheet_sky
from .catalog_deep import sheet_devices, sheet_firmware, sheet_machine, sheet_storage
from .callouts_sheet import sheet_callouts
from .file_links_sheet import sheet_file_links
from .off_host_sheet import sheet_off_host
from .sky_sheet import sheet_sky as sheet_adr_316


ROOT = Path(__file__).resolve().parents[3]
ENTRY = "docs/scripts/visual-guide"
GUIDE = ROOT / "docs" / "guide" / "visual-guide.md"
GUIDE_DIR = ROOT / "docs" / "guide" / "figures"
ARCHITECTURE = ROOT / "docs" / "architecture"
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
# Concept sheets drawn for decision records, each with the file it is written to, under
# docs/architecture/ in its record's folder.
OTHER_SHEETS = {
    "adr-203": (sheet_file_links, "collector/figures/ADR-203-file-links.svg"),
    "adr-303": (sheet_adr_303, "viewer/figures/ADR-303-terminals.svg"),
    "adr-304": (sheet_adr_304, "viewer/figures/ADR-304-strata.svg"),
    "adr-305-sky": (sheet_sky, "viewer/figures/ADR-305-sky.svg"),
    "adr-305-networks": (sheet_networks, "viewer/figures/ADR-305-networks.svg"),
    "adr-305-groups": (sheet_groups, "viewer/figures/ADR-305-groups.svg"),
    "adr-305-devices": (sheet_devices, "viewer/figures/ADR-305-devices.svg"),
    "adr-305-machine": (sheet_machine, "viewer/figures/ADR-305-machine.svg"),
    "adr-305-storage": (sheet_storage, "viewer/figures/ADR-305-storage.svg"),
    "adr-305-firmware": (sheet_firmware, "viewer/figures/ADR-305-firmware.svg"),
    "adr-307": (sheet_callouts, "viewer/figures/ADR-307-inspector.svg"),
    "adr-310": (sheet_adr_310, "viewer/figures/ADR-310-control-panel.svg"),
    "adr-311": (sheet_slots, "viewer/figures/ADR-311-panel-slots.svg"),
    "adr-312": (sheet_adr_312, "viewer/figures/ADR-312-camera-sequencing.svg"),
    "adr-313": (sheet_ghosts, "viewer/figures/ADR-313-ghosts.svg"),
    "adr-314": (sheet_routing, "viewer/figures/ADR-314-routing.svg"),
    "adr-315": (sheet_off_host, "viewer/figures/ADR-315-off-host-lines.svg"),
    "adr-316": (sheet_adr_316, "viewer/figures/ADR-316-sky.svg"),
}
EVERY = {**GUIDE_SHEETS, **{name: draw for name, (draw, _) in OTHER_SHEETS.items()}}


def destination(name):
    if name in OTHER_SHEETS:
        return ARCHITECTURE / OTHER_SHEETS[name][1]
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
        epilog="With no SHEET, every guide sheet; a decision record's concept sheet (adr-N) only when named.")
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
