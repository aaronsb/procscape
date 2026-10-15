"""The camera rules ADR-312 proposes, as plain functions the concept sheet runs: the critically
damped pursuer, the follow's eye and look blend, the padding factor, and a simulated follow.

These values are the record's, not the viewer's: nothing here is built yet, so none of them
is mirrored from Rust or checked by drift.py."""

import math
from .model import add, length, scale, sub, unit

# The pursuer (decision 1).
TIME_CONSTANT = 0.12
TURN_CAP = math.radians(120)
# The follow (decision 5).
FOLLOW_SPEED = 12.0
BEHIND = 4.0
ABOVE = 2.0
AHEAD = 6.0
FAR_WEIGHT = 1 / 3
NEAR_RUN = 24.0
LOOK_PITCH = (-1.0, 0.6)
# Orienting padding (decision 6): the clock's target rate by yaw error, and the time the clock
# takes to rise from held to full speed once the target allows it.
PAD_FROM = math.radians(45)
PAD_HOLD = math.radians(90)
RESUME = 0.6
# The camera rail (decision 5): kept points at least this far apart, a centripetal Catmull-Rom
# through them sampled this finely, and the farthest it may stray from the drawn centreline.
RAIL_SPACING = 2.0
RAIL_STEP = 0.1
RAIL_SLACK = 1.0
# Framing (decision 4).
FILL = 0.6
FOV = math.pi / 4
STEP = 1 / 60


def smoothstep(t):
    t = max(0.0, min(1.0, t))
    return t * t * (3 - 2 * t)


def wrap(a):
    """An angle on the shorter way round, in (-pi, pi]."""
    a = math.fmod(a + math.pi, 2 * math.pi)
    if a <= 0:
        a += 2 * math.pi
    return a - math.pi


def spring(x, v, goal, dt, tau=TIME_CONSTANT):
    """One exact step of a critically damped spring toward `goal`."""
    w = 1 / tau
    e = x - goal
    k = (v + w * e) * dt
    ex = math.exp(-w * dt)
    return goal + (e + k) * ex, (v - w * k) * ex


def look_weight(left):
    """How far the look turns from the bus toward the destination, by the path left to run."""
    return FAR_WEIGHT + (1 - FAR_WEIGHT) * smoothstep(1 - left / NEAR_RUN)


def padding(error):
    """The rate a path's clock aims for, by the yaw error: full within 45°, held past 90°."""
    e = abs(error)
    if e <= PAD_FROM:
        return 1.0
    return max(0.0, (PAD_HOLD - e) / (PAD_HOLD - PAD_FROM))


def clock_rate(rate, target, dt):
    """The clock's rate this frame: it falls to its target at once, so the travel never outruns
    the swing, and rises toward it by at most 1/RESUME a second, a steady acceleration from a hold
    to full speed while the swing finishes."""
    return target if target < rate else min(target, rate + dt / RESUME)


def yaw_of(d):
    """Yaw of a view direction: the orbit's and fly mode's, looking along -z at zero."""
    return math.atan2(-d[0], -d[2])


def pitch_of(d):
    return math.asin(max(-1.0, min(1.0, unit(d)[1])))


def slerp(a, b, t):
    a, b = unit(a), unit(b)
    c = max(-1.0, min(1.0, sum(x * y for x, y in zip(a, b))))
    th = math.acos(c)
    if th < 1e-6:
        return a
    s = math.sin(th)
    return unit(add(scale(a, math.sin((1 - t) * th) / s), scale(b, math.sin(t * th) / s)))


def framing_distance(radius, fov=FOV):
    return radius / (FILL * math.tan(fov / 2))


def thin(points, spacing=RAIL_SPACING):
    """The indices of `points` kept for the rail: the first, each next one at least `spacing`
    from the last kept, and the last."""
    kept = [0]
    for i in range(1, len(points) - 1):
        if length(sub(points[i], points[kept[-1]])) >= spacing:
            kept.append(i)
    if len(points) > 1:
        if len(kept) > 1 and length(sub(points[-1], points[kept[-1]])) < spacing / 2:
            kept.pop()
        kept.append(len(points) - 1)
    return kept


def catmull_rom(ctrl, step=RAIL_STEP):
    """A centripetal Catmull-Rom curve through `ctrl` (alpha 0.5), sampled about every `step`;
    each end is extended by mirroring its neighbour."""
    if len(ctrl) < 2:
        return list(ctrl)
    pts = [sub(scale(ctrl[0], 2), ctrl[1]), *ctrl, sub(scale(ctrl[-1], 2), ctrl[-2])]
    out = [ctrl[0]]
    for i in range(1, len(pts) - 2):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[i + 1], pts[i + 2]
        t0 = 0.0
        t1 = t0 + max(length(sub(p1, p0)), 1e-6) ** 0.5
        t2 = t1 + max(length(sub(p2, p1)), 1e-6) ** 0.5
        t3 = t2 + max(length(sub(p3, p2)), 1e-6) ** 0.5
        n = max(1, math.ceil(length(sub(p2, p1)) / step))
        for k in range(1, n + 1):
            t = t1 + (t2 - t1) * k / n

            def lerp(a, b, ta, tb):
                return add(scale(a, (tb - t) / (tb - ta)), scale(b, (t - ta) / (tb - ta)))
            a1, a2, a3 = lerp(p0, p1, t0, t1), lerp(p1, p2, t1, t2), lerp(p2, p3, t2, t3)
            b1, b2 = lerp(a1, a2, t0, t2), lerp(a2, a3, t1, t3)
            out.append(lerp(b1, b2, t1, t2))
    return out


def to_polyline(p, points):
    """How far `p` lies from the polyline `points`."""
    best = math.inf
    for a, b in zip(points, points[1:]):
        ab = sub(b, a)
        n = sum(x * x for x in ab)
        t = 0.0 if n < 1e-12 else max(0.0, min(1.0, sum(x * y for x, y in zip(sub(p, a), ab)) / n))
        best = min(best, length(sub(p, add(a, scale(ab, t)))))
    return best


def rail(drawn, spacing=RAIL_SPACING, slack=RAIL_SLACK):
    """The camera's rail along a drawn centreline: its points thinned to `spacing` and a
    centripetal Catmull-Rom through them. Where that strays past `slack` from the centreline, the
    whole line is thinned again at three quarters of the spacing, so no cluster comes back."""
    while True:
        curve = catmull_rom([drawn[i] for i in thin(drawn, spacing)])
        if spacing <= RAIL_STEP * 4 or max(to_polyline(q, drawn) for q in curve) <= slack:
            return curve
        spacing *= 0.75


def turning(points, window=1.0):
    """The sharpest turn along `points`, in radians per unit of length, measured over `window`."""
    path = Path(points)
    worst, s = 0.0, window
    while s + window <= path.total:
        a, b, c = path.at(s - window), path.at(s), path.at(s + window)
        u, v = unit(sub(b, a)), unit(sub(c, b))
        cos = max(-1.0, min(1.0, sum(x * y for x, y in zip(u, v))))
        worst = max(worst, math.acos(cos) / window)
        s += window / 4
    return worst


class Path:
    """A centreline sampled by 3D length (progress) and by plan length."""

    def __init__(self, points):
        self.points = points
        self.s, self.h = [0.0], [0.0]
        for a, b in zip(points, points[1:]):
            d = sub(b, a)
            self.s.append(self.s[-1] + length(d))
            self.h.append(self.h[-1] + math.hypot(d[0], d[2]))
        self.total = self.s[-1]
        first = next(sub(b, a) for a, b in zip(points, points[1:]) if math.hypot(b[0] - a[0], b[2] - a[2]) > 1e-9)
        self.back = unit((first[0], 0.0, first[2]))

    def _at(self, key, value):
        xs = self.s if key == "s" else self.h
        value = max(0.0, min(xs[-1], value))
        for i in range(len(xs) - 1):
            if xs[i + 1] >= value and xs[i + 1] > xs[i]:
                t = (value - xs[i]) / (xs[i + 1] - xs[i])
                a, b = self.points[i], self.points[i + 1]
                return add(a, scale(sub(b, a), t)), i, t
        return self.points[-1], len(xs) - 2, 1.0

    def at(self, s):
        return self._at("s", s)[0]

    def plan_length(self, s):
        _, i, t = self._at("s", s)
        return self.h[i] + (self.h[i + 1] - self.h[i]) * t

    def plan_at(self, h):
        if h < 0:
            p = self.points[0]
            return (p[0] + self.back[0] * h, p[2] + self.back[2] * h)
        p, i, t = self._at("h", h)
        if self.h[i + 1] == self.h[i]:
            # A vertical piece: its plan point is its foot's.
            p = self.points[i]
        return (p[0], p[2])

    def mean_height(self, s, n=24):
        return sum(self.at(max(0.0, s - BEHIND + BEHIND * k / (n - 1)))[1] for k in range(n)) / n


def desired(path, s, goal):
    """The follow's desired eye and look direction at progress `s`, toward `goal`."""
    px, pz = path.plan_at(path.plan_length(s) - BEHIND)
    eye = (px, ABOVE + path.mean_height(s), pz)
    ahead = path.at(min(path.total, s + AHEAD))
    d = slerp(sub(ahead, eye), sub(goal, eye), look_weight(path.total - s))
    pitch = max(LOOK_PITCH[0], min(LOOK_PITCH[1], pitch_of(d)))
    return eye, yaw_of(d), pitch, ahead


def simulate(path, goal, s0=0.0, speed=FOLLOW_SPEED, dt=STEP, start=None, until=None):
    """A follow from `s0` to the end (or for `until` seconds) under a fixed step, from the
    desired pose at rest or from `start`, an actual (eye, velocity, yaw, yaw speed): each frame's
    time, progress, actual eye and yaw, desired yaw, clock rate and the pursuer's state."""
    s = s0
    rate = 1.0
    if start:
        eye, vel, yaw, yaw_v = start
        vel = list(vel)
    else:
        eye, yaw, _, _ = desired(path, s, goal)
        vel, yaw_v = [0.0, 0.0, 0.0], 0.0
    frames = []
    t = 0.0
    while until is None or t < until:
        want_eye, want_yaw, _, _ = desired(path, s, goal)
        nxt = [spring(eye[k], vel[k], want_eye[k], dt) for k in range(3)]
        eye = tuple(p for p, _ in nxt)
        vel = [v for _, v in nxt]
        goal_yaw = yaw + wrap(want_yaw - yaw)
        new, yaw_v = spring(yaw, yaw_v, goal_yaw, dt)
        turn = max(-TURN_CAP * dt, min(TURN_CAP * dt, new - yaw))
        yaw = wrap(yaw + turn)
        yaw_v = max(-TURN_CAP, min(TURN_CAP, yaw_v))
        rate = clock_rate(rate, padding(wrap(want_yaw - yaw)), dt)
        frames.append((t, s, eye, yaw, want_yaw, rate, (tuple(vel), yaw_v)))
        if s >= path.total:
            break
        s = min(path.total, s + speed * rate * dt)
        t += dt
    return frames
