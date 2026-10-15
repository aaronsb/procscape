"""The numbers docs/guide/visual-guide.md quotes, built from the values, so --check can
tell when the prose and the viewer part."""

from .values import ARROW_OFFSET, ARROW_PERIOD, MUTE, TERM_LABEL_REACH, TERM_LINGER, TRUNK_AT
from .svg import g, pct

# Each phrase the guide must contain, and the values it quotes.
PHRASES = [
    (f"muted {pct(MUTE)} toward the floor's colour", "MUTE"),
    (f"once there are {TRUNK_AT} of them", "TRUNK_AT"),
    (f"start {g(ARROW_OFFSET)} band widths from the band's origin and repeat every {g(ARROW_PERIOD)}",
     "ARROW_OFFSET, ARROW_PERIOD"),
    (f"holds its last count for {g(TERM_LINGER)} s", "TERM_LINGER"),
    (f"labelled within {g(TERM_LABEL_REACH)} of the camera", "TERM_LABEL_REACH"),
]


def check(guide_path):
    """One message per phrase the guide no longer carries."""
    text = " ".join(guide_path.read_text(encoding="utf-8").split())
    return [f"{guide_path.name} lacks “{phrase}” (from {names})" for phrase, names in PHRASES
            if phrase not in text]
