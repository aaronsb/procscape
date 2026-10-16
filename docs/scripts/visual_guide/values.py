"""The viewer's values the sheets mirror, and the sheets' own look.

A value the viewer defines carries its source as a trailing `# path:SELECTOR`,
the path under crates/. `drift.py` reads these comments and checks each value
against the Rust it names (see there for the selectors). A value without one
belongs to the sheets.
"""

KIB, MIB, GIB = 1 << 10, 1 << 20, 1 << 30

# ------------------------------------------------------------ colours

CATEGORY_NAMES = [  # procscape/src/category.rs:NAMES[]
    "graphics", "storage", "memory", "network", "devices", "security", "message bus", "media",
    "kernel core", "services", "shell & dev", "apps", "other",
]
CATEGORY_COLOURS = [  # procscape/src/palette.rs:CATEGORIES[]
    "#ff5fa8", "#f5b84a", "#a98bff", "#4fa8ff", "#ff8f4d", "#ff7a7a", "#3fd9b0", "#d6e65a",
    "#93a4b8", "#d8dee6", "#7ee07e", "#8be9fd", "#bef6e8",
]
CATEGORIES = list(zip(CATEGORY_NAMES, CATEGORY_COLOURS))
CAT = dict(CATEGORIES)

# Order mirrored from procscape-protocol/src/classify.rs Role::ALL, not checked by drift.py (#58).
ROLE_NAMES = [  # procscape-protocol/src/classify.rs:fn label
    "guard", "kernel", "stack", "heap", "shared", "code", "writable", "read-only",
]
# Order mirrored from procscape-protocol/src/classify.rs Role::ALL, not checked by drift.py (#58).
ROLE_COLOURS = [  # procscape-protocol/src/classify.rs:fn rgb
    "#0f1d26", "#7a8696", "#ab8add", "#6cda92", "#e8a65a", "#5ddad4", "#347d91", "#244b5e",
]
ROLES = list(zip(ROLE_NAMES, ROLE_COLOURS))
ROLE = dict(ROLES)

BACKGROUND = "#03090e"  # procscape/src/palette.rs:BACKGROUND
FLOOR_ALBEDO = "#020609"  # procscape/src/palette.rs:FLOOR
GRID = "#1c3c4c"  # procscape/src/palette.rs:GRID
SELECTION = "#d1ffce"  # procscape/src/palette.rs:SELECTION

# The dark sky (ADR-316): overhead, just above the band's glow, and the band's peak; below the
# band it is BACKGROUND. The glow's reach above and below the band, radians as e-folds.
SKY_ZENITH = "#010306"  # procscape/src/palette.rs:SKY_ZENITH
SKY_LOW = "#040c13"  # procscape/src/palette.rs:SKY_LOW
SKY_BAND = "#0c212c"  # procscape/src/palette.rs:SKY_BAND
GLOW_UP = 0.07  # procscape/src/skybox.rs:GLOW_UP
GLOW_DOWN = 0.018  # procscape/src/skybox.rs:GLOW_DOWN

# Pattern inks in Pattern order: solid, diagonal, dots, crosshatch, vertical. Order mirrored from
# procscape/src/faceted.rs Pattern::bits, not checked by drift.py (#58).
PATTERN_INKS = [  # procscape/src/faceted.rs:fn ink
    "#000000", "#ffb020", "#f2f2f2", "#ff4060", "#9fe8ff",
]
SHADER_INKS = [  # procscape/src/faceted.wesl:INKS[]
    "#000000", "#ffb020", "#f2f2f2", "#ff4060", "#9fe8ff",
]
INK = dict(zip(("solid", "diagonal", "dots", "crosshatch", "vertical"), PATTERN_INKS))

# Order mirrored from procscape/src/cards.rs Mark::ALL, not checked by drift.py (#58).
MARK_NAMES = [  # procscape/src/cards.rs:fn label
    "write + exec", "deleted file", "shared", "address cage",
]
# Mirrored from procscape/src/palette.rs fn mark_pattern, not checked by drift.py (#58).
MARK_PATTERNS = ["diagonal", "crosshatch", "dots", "vertical"]
MARKS = [(name, p, INK[p]) for name, p in zip(MARK_NAMES, MARK_PATTERNS)]
MARK = {name: (pattern, ink) for name, pattern, ink in MARKS}

# Order mirrored from procscape/src/routes/mod.rs Kind::ALL, not checked by drift.py (#58).
KIND_NAMES = [  # procscape/src/routes/mod.rs:fn label
    "unix socket", "pipe", "network socket", "shared resource",
]
# Patterns and marks mirrored from procscape/src/buses.rs fn pattern and fn arrows, not checked by
# drift.py (#58).
KINDS = list(zip(KIND_NAMES, ["solid", "diagonal", "dots", "crosshatch"], ["two", "one", "two", None]))
KIND = {name: (pattern, arrows) for name, pattern, arrows in KINDS}
PATTERN_NAMES = {"diagonal": "diagonal stripes", "crosshatch": "crosshatch", "dots": "dots",
                 "vertical": "upright stripes"}

# ------------------------------------------------------------ towers and cards

FOOTPRINT = 2.2  # procscape/src/tower_parts.rs:FOOTPRINT
LID_OVERHANG = 0.3  # procscape/src/tower_parts.rs:LID_OVERHANG
LID_HEIGHT = 0.35  # procscape/src/tower_parts.rs:LID_HEIGHT
CARD_GAP = 0.12  # procscape/src/tower_parts.rs:CARD_GAP
CARD_GAP_SHARE = 0.4  # procscape/src/tower_parts.rs:CARD_GAP_SHARE
BROKEN_END = 0.3  # procscape/src/tower_parts.rs:BROKEN_END
SOLID_WIDTH = 0.8  # procscape/src/tower_parts.rs:SOLID_WIDTH
SOLID_HEIGHT = 2.0  # procscape/src/tower_parts.rs:SOLID_HEIGHT
MAX_CARDS = 64  # procscape/src/cards.rs:MAX_CARDS
GAMMA = 1 / 3  # procscape/src/cards.rs:GAMMA
CARD_HEIGHT = 0.25  # procscape/src/cards.rs:CARD_HEIGHT
MIN_CARD_HEIGHT = 0.06  # procscape/src/cards.rs:MIN_CARD_HEIGHT
MIN_WIDTH = 0.6  # procscape/src/cards.rs:MIN_WIDTH
MAX_WIDTH = 3.0  # procscape/src/cards.rs:MAX_WIDTH
BREAK_HEIGHT = 4.0  # procscape/src/cards.rs:BREAK_HEIGHT
MIN_BREAK_HEIGHT = 1.0  # procscape/src/cards.rs:MIN_BREAK_HEIGHT
TOWER_CAP = 16.0  # procscape/src/cards.rs:TOWER_CAP
FIT_HEIGHT = 0.9 * TOWER_CAP  # procscape/src/slots.rs:FIT_HEIGHT
GUARD_BYTES = 4096  # procscape/src/cards.rs:GUARD_BYTES
NOMINAL_HEIGHT = 8.0  # procscape/src/cards.rs:NOMINAL_HEIGHT
RESERVATION_BYTES = 1 << 30  # procscape-protocol/src/classify.rs:RESERVATION_BYTES
FAMILY_RAMP = 1 / 6  # procscape/src/palette.rs:RAMP

LABEL_LIFT = 0.6  # procscape/src/labels.rs:LIFT
LABEL_FONT = 12.0  # procscape/src/labels.rs:TOWER_FONT

OUTLINE_MARGIN = 0.3  # procscape/src/select.rs:OUTLINE_MARGIN
OUTLINE_LIFT = 0.1  # procscape/src/select.rs:OUTLINE_LIFT

CELL_X = 9.6  # procscape-layout/src/lib.rs:CELL(0)
CELL_Z = 13.0  # procscape-layout/src/lib.rs:CELL(1)
GRID_CELL = 4.8  # procscape/src/scene.rs:GRID_CELL

# ------------------------------------------------------------ buses

BAND_WIDTH = 0.3  # procscape/src/routes/mod.rs:BAND_WIDTH
BAND_HEIGHT = 0.1  # procscape/src/routes/mod.rs:BAND_HEIGHT
TRUNK_HEIGHT = 0.2  # procscape/src/routes/mod.rs:TRUNK_HEIGHT
SLOT_GAP = 0.04  # procscape/src/routes/mod.rs:SLOT_GAP
PITCH = BAND_WIDTH + SLOT_GAP
LANE_GAP = 0.1  # procscape/src/routes/mod.rs:GAP
LIFT = 0.15  # procscape/src/routes/mod.rs:LIFT
CLEAR = 0.15  # procscape/src/routes/mod.rs:CLEAR
RAMP = 0.3  # procscape/src/routes/mod.rs:RAMP
STUB = 0.4  # procscape/src/routes/mod.rs:STUB
TRUNK_AT = 8  # procscape/src/routes/mod.rs:TRUNK_AT
TRUNK_MAX_WIDTH = 1.2  # procscape/src/routes/mod.rs:fn trunk_width/min(0)
TURN_RADIUS = 0.5  # procscape/src/routes/turns.rs:TURN_RADIUS
FLATWISE_RADIUS = 0.2  # procscape/src/sweep.rs:FLATWISE_RADIUS
WEDGES = 5  # procscape/src/sweep.rs:WEDGES
TAPER = 0.3  # procscape/src/sweep.rs:TAPER
BOX_MARGIN = 0.3  # procscape/src/buses.rs:BOX_MARGIN
MUTE = 0.45  # procscape/src/buses.rs:MUTE
BUS_TINT = 0.35  # procscape/src/buses.rs:TINT

# ------------------------------------------------------------ terminals (ADR-303)

TERM_BALL = 0.8  # procscape/src/terminals/class.rs:BALL
TERM_BOX_W = 0.8  # procscape/src/terminals/class.rs:BOX(0)
TERM_BOX_H = 1.2  # procscape/src/terminals/class.rs:BOX(1)
TERM_BOX_D = 0.8  # procscape/src/terminals/class.rs:BOX(2)
TERM_CLOUD_W = 1.2  # procscape/src/terminals/class.rs:CLOUD(0)
TERM_CLOUD_H = 0.7  # procscape/src/terminals/class.rs:CLOUD(1)
TERM_CLOUD_D = 0.8  # procscape/src/terminals/class.rs:CLOUD(2)
TERM_SCALE_STEP = 0.25  # procscape/src/terminals/class.rs:SCALE_STEP
TERM_SCALE_MAX = 2.0  # procscape/src/terminals/class.rs:SCALE_MAX
TERM_LINGER = 5.0  # procscape/src/terminals/linger.rs:LINGER_SECONDS
TERM_DASH_WIDTH = 1.5  # procscape/src/terminals/draw.rs:DASH_WIDTH_PX
TERM_DASH = 6.0  # procscape/src/terminals/draw.rs:DASH_PX
TERM_DASH_GAP = 4.0  # procscape/src/terminals/draw.rs:DASH_GAP_PX
TERM_CLOUD_GREYS = ["#8a95a0"]  # procscape/src/terminals/draw.rs:CLOUD_GREY[]
TERM_UNPLACED_STUBS = ["#5d6873"]  # procscape/src/terminals/draw.rs:UNPLACED_STUB[]
TERM_STUB = 0.4  # procscape/src/terminals/place.rs:STUB
TERM_REACH = 1.8  # procscape/src/terminals/place.rs:REACH
TERM_SPACING = 0.3  # procscape/src/terminals/place.rs:SPACING
TERM_GAP = 0.1  # procscape/src/terminals/place.rs:GAP
# The farthest an end-piece's far side stands from the face: past REACH when the end-piece is
# too deep to leave a floor run, at most the stub's reach and a band width from the face plus
# the deepest end-piece at its largest (2.3; terminals/place.rs tests pin it).
TERM_REACH_MAX = TERM_STUB + BAND_WIDTH + TERM_SCALE_MAX * max(TERM_BALL, TERM_BOX_D, TERM_CLOUD_D)
TERM_LABEL_REACH = 45.0  # procscape/src/labels.rs:TERMINAL_REACH
TERM_LABEL_FONT = 11.0  # procscape/src/labels.rs:TERMINAL_FONT
BALL_ICON = "#c8d0d8"  # procscape/src/legend.rs:BALL_ICON
TERM_CLOUD_GREY = TERM_CLOUD_GREYS[0]
TERM_UNPLACED_STUB = TERM_UNPLACED_STUBS[0]
# The ephemeral range and the classes' names mirrored from procscape/src/terminals/class.rs
# EPHEMERAL and Class::label, not checked by drift.py (#58).
EPHEMERAL = (32768, 60999)
CLASS_NAMES = ["listening port", "peer unseen", "unplaced socket"]

# ------------------------------------------------------------ the faceted shader

PERIOD = 0.4  # procscape/src/faceted.wesl:PERIOD
STRIPE = 0.16  # procscape/src/faceted.wesl:STRIPE
HATCH = 0.1  # procscape/src/faceted.wesl:HATCH
DOT = 0.22  # procscape/src/faceted.wesl:DOT
PATTERN_PX = 6.0  # procscape/src/faceted.wesl:PATTERN_PX
SHADER_BUS_TINT = 0.35  # procscape/src/faceted.wesl:BUS_TINT
ARROW_TINT = 0.8  # procscape/src/faceted.wesl:ARROW_TINT
ARROW_OFFSET = 2.0  # procscape/src/faceted.wesl:ARROW_OFFSET
ARROW_PERIOD = 8.0  # procscape/src/faceted.wesl:ARROW_PERIOD
ARROW_LENGTH = 0.8  # procscape/src/faceted.wesl:ARROW_LENGTH
ARROW_BASE = 0.7  # procscape/src/faceted.wesl:ARROW_BASE
ARROW_GAP = 0.55  # procscape/src/faceted.wesl:ARROW_GAP
ARROW_CLEAR = 0.15  # procscape/src/faceted.wesl:ARROW_CLEAR
EDGE_SHADE = 0.45  # procscape/src/faceted.rs:fn default/new(0)

# ------------------------------------------------------------ the legend

LEGEND_SWATCH = 10.0  # procscape/src/legend.rs:fn inked_row/vec2(0)
LEGEND_FONT = 11.0  # procscape/src/legend.rs:fn inked_row/size(0)
LEGEND_PERIOD = 4.0  # procscape/src/legend.rs:PATTERN_PERIOD
MARK_GROUND = "#3a444e"  # procscape/src/legend.rs:MARK_GROUND
LEGEND_FILL = "#03090e"  # procscape/src/legend.rs:fn legend/from_rgba_unmultiplied(rgb)
LEGEND_EDGE = "#1c3c4c"  # procscape/src/legend.rs:fn legend/from_rgb(rgb)
LEGEND_MARGIN = 12.0  # procscape/src/legend.rs:fn legend/vec2(0)
SWATCH_OUTLINE = "#5a5a5a"  # procscape/src/legend.rs:fn inked_row/from_gray(grey)
ARROW_INK = "#e8e8e8"  # procscape/src/legend.rs:fn arrow_row/from_gray(grey)

# ------------------------------------------------------------ the strata frame (ADR-308)

FLOOR_HEIGHT = 18.0  # procscape-layout/src/lib.rs:FLOOR_HEIGHT
FLOOR_MARGIN = 24.0  # procscape/src/scene.rs:FLOOR_MARGIN
OBJECT_BAND = 16.0  # procscape-layout/src/strata.rs:OBJECT_BAND
STRATUM_PITCH = 2 * FLOOR_HEIGHT  # procscape-layout/src/strata.rs:STRATUM_PITCH
HORIZON_PITCHES = 3.0  # procscape-layout/src/strata.rs:HORIZON_PITCHES
DECK_PITCHES = 2.0  # procscape-layout/src/strata.rs:DECK_PITCHES
HORIZON_CLEARANCE = 2.0  # procscape-layout/src/strata.rs:HORIZON_CLEARANCE
# Order mirrored from procscape-layout/src/strata.rs Stratum::ALL, not checked by drift.py (#58).
STRATUM_NAMES = [  # procscape-layout/src/strata.rs:fn name
    "sky", "horizon", "ground", "machine", "storage", "bedrock",
]
STRATUM_HOLDS = [  # procscape-layout/src/strata.rs:fn holds
    "remote endpoints", "network interfaces", "processes", "cores, memory, device nodes",
    "disks, filesystems", "firmware, EFI variables, TPM",
]
# Mirrored from procscape/src/strata.rs fn drawn, not checked by drift.py: the ground's
# objects, storage's and bedrock's firmware are drawn.
DRAWN = {"ground", "storage", "bedrock"}
NOT_DRAWN_TEXT = ["not yet drawn"]  # procscape/src/strata.rs:NOT_DRAWN[]
NOT_DRAWN = NOT_DRAWN_TEXT[0]
# The neutral for what no category classifies: the strata frame, and ADR-303's terminals.
STEEL = "#9aa6b2"  # procscape/src/palette.rs:STEEL
PLATE_ALPHA = 0.04  # procscape/src/strata.rs:PLATE_ALPHA
STRATUM_FONT = 14.0  # procscape/src/labels.rs:STRATUM_FONT
STRATUM_EDGE = 12.0  # procscape/src/labels.rs:STRATUM_EDGE_PX
STRATA_DIM = "#666666"  # procscape/src/strata.rs:fn legend_rows/from_gray(grey)
STRATA_NOTE_FONT = 10.0  # procscape/src/strata.rs:NOTE_FONT

# ------------------------------------------------------------ firmware on bedrock (ADR-305 §11)

FIRMWARE_SYSTEM = 4.8  # procscape/src/firmware/mod.rs:SYSTEM_SIDE
FIRMWARE_DEVICE = 2.4  # procscape/src/firmware/mod.rs:DEVICE_SIDE
FIRMWARE_THICK = 0.3  # procscape/src/firmware/mod.rs:THICKNESS
FIRMWARE_TPM = 1.2  # procscape/src/firmware/mod.rs:TPM_SIDE
FIRMWARE_GAP = 2.4  # procscape/src/firmware/mod.rs:GAP

# ------------------------------------------------------------ beams (ADR-305 §4)

# Riser spots, fixed in the cell's coordinates: two rows of twelve along x, floor k taking spot k.
SPOT_Z = 5.65  # procscape/src/beams/shape.rs:SPOT_Z
SPOT_ROW = 0.3  # procscape/src/beams/shape.rs:SPOT_ROW
SPOT_X0 = -4.4  # procscape/src/beams/shape.rs:SPOT_X0
SPOT_DX = 0.8  # procscape/src/beams/shape.rs:SPOT_DX
# The stub's slot past the terminal row, and how far short of the spot's depth it ran along x
# before turning into +z for the climb, as ADR-304's revision and the sheets published with it
# draw it. The viewer's line no longer jogs (ADR-315), so JOG mirrors no source.
SLOT_SPACING = 0.3  # procscape/src/beams/shape.rs:SLOT_SPACING
JOG = TURN_RADIUS + FLATWISE_RADIUS
# A beam's collar: a square frame lying in the horizon's plane.
COLLAR = 1.2  # procscape/src/beams/shape.rs:COLLAR
COLLAR_BAR = 0.25  # procscape/src/beams/shape.rs:COLLAR_BAR
COLLAR_THICK = 0.15  # procscape/src/beams/shape.rs:COLLAR_THICK

# ------------------------------------------------------------ the inspector (ADR-309)

INSPECT_GAP = 40.0  # procscape/src/inspector/place.rs:GAP_PX
INSPECT_EDGE = 12.0  # procscape/src/inspector/place.rs:EDGE_PX
INSPECT_CLEAR = 8.0  # procscape/src/inspector/place.rs:CLEAR_PX
HAIRLINE_TAIL = 10.0  # procscape/src/inspector/place.rs:TAIL_PX
HAIRLINE_LAND = 14.0  # procscape/src/inspector/mod.rs:LAND_PT
HAIRLINE_WIDTH = 1.5  # procscape/src/inspector/mod.rs:LEADER_WIDTH
HAIRLINE_ALPHA = 0.9  # procscape/src/inspector/mod.rs:LEADER_ALPHA
HAIRLINE_DOT = 3.0  # procscape/src/inspector/mod.rs:DOT_RADIUS
HAIRLINE_DASH = 4.0  # procscape/src/inspector/mod.rs:DASH_PT
HAIRLINE_DASH_GAP = 3.0  # procscape/src/inspector/mod.rs:DASH_GAP_PT
HAIRLINE_ARROW = 9.0  # procscape/src/inspector/mod.rs:ARROW_PT
PANEL_WIDTH = 300.0  # procscape/src/details.rs:PANEL_WIDTH
# Mirrored from procscape/src/inspector/mod.rs DOCK_KEY, not checked by drift.py.
DOCK_KEY = "I"

# ------------------------------------------------------------ the sheets' own look

PAGE = BACKGROUND
PANEL = "#06121a"
PANEL_EDGE = "#1c3c4c"
TEXT = "#d8dee6"
DIM = "#8a9aa8"
LEADER = "#5f7584"
FLOOR = "#08151d"  # lighter than the viewer's floor, so the plan reads on the page
FONT = "DejaVu Sans, Verdana, sans-serif"
# Light on each visible face, as a factor in linear light: from the default orbit the
# sun lights +z faces and the weaker fill opposite it lights +x faces.
TOP_LIGHT, Z_LIGHT, X_LIGHT = 1.0, 0.72, 0.5
