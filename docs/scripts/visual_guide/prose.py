"""The numbers docs/guide/visual-guide.md quotes, built from the values, so --check can
tell when the prose and the viewer part."""

from .values import (
    ARROW_OFFSET, ARROW_PERIOD, DECK_PITCHES, DOCK_KEY, HAIRLINE_WIDTH, HORIZON_CLEARANCE,
    HORIZON_PITCHES, INSPECT_EDGE, INSPECT_GAP, MUTE, NOT_DRAWN, PLATE_ALPHA, STRATUM_PITCH,
    TERM_LABEL_REACH, TERM_LINGER, TRUNK_AT,
)
from .svg import g, pct

# Each phrase the guide must contain, and the values it quotes.
PHRASES = [
    (f"muted {pct(MUTE)} toward the floor's colour", "MUTE"),
    (f"once there are {TRUNK_AT} of them", "TRUNK_AT"),
    (f"start {g(ARROW_OFFSET)} band widths from the band's origin and repeat every {g(ARROW_PERIOD)}",
     "ARROW_OFFSET, ARROW_PERIOD"),
    (f"holds its last count for {g(TERM_LINGER)} s", "TERM_LINGER"),
    (f"labelled within {g(TERM_LABEL_REACH)} of the camera", "TERM_LABEL_REACH"),
    (f'every other label ends "{NOT_DRAWN}"', "NOT_DRAWN"),
    (f"steel at {pct(PLATE_ALPHA)}", "PLATE_ALPHA"),
    (f"the plates {g(STRATUM_PITCH)} apart: the machine's at −{g(STRATUM_PITCH)}, storage's at "
     f"−{g(2 * STRATUM_PITCH)} and bedrock's at −{g(3 * STRATUM_PITCH)}", "STRATUM_PITCH"),
    (f"{g(HORIZON_PITCHES)} floor pitches above the highest floor, at 18·(F+{g(HORIZON_PITCHES)})",
     "HORIZON_PITCHES"),
    (f"{g(DECK_PITCHES)} pitches higher at 18·(F+{g(HORIZON_PITCHES + DECK_PITCHES)})",
     "HORIZON_PITCHES, DECK_PITCHES"),
    (f"within {g(HORIZON_CLEARANCE)} of the horizon", "HORIZON_CLEARANCE"),
    (f"The panel stands {g(INSPECT_GAP)} px beside the object's outline", "INSPECT_GAP"),
    (f"stays {g(INSPECT_EDGE)} px inside the window", "INSPECT_EDGE"),
    (f"A hairline {g(HAIRLINE_WIDTH)} px wide", "HAIRLINE_WIDTH"),
    (f"`{DOCK_KEY}`, or the panel's dock button, docks the panel", "DOCK_KEY"),
]


def check(guide_path):
    """One message per phrase the guide no longer carries."""
    text = " ".join(guide_path.read_text(encoding="utf-8").split())
    return [f"{guide_path.name} lacks “{phrase}” (from {names})" for phrase, names in PHRASES
            if phrase not in text]
