"""synthcar - the optional car for synthgen.py (--car).

Kept in its own file so it is easy to remove: without --car, synthgen never
loads this and renders exactly as before.

The car is a low-poly 3D wireframe model of a DeLorean-like 80s coupe, in the
right lane of the road: neon edges over dark faces that hide what is behind
them, louvres on the sloping rear window, a grid of square taillights, and
dark tyres on the road.

It is drawn the way synthwave art usually shows a car: from straight behind
at about roof height, not from the scene's own high camera (from up there a
low car turns into a box). It still turns a little with the bends.
"""

import math

import cairo

# The model, in car widths: x across (-0.5..0.5), y up, z forward from the rear.
LENGTH = 2.25
BOTTOM, BELT = 0.14, 0.30          # underside and the crease along the flank
# Cross-sections of the lower body: z, then (half width, height) at the top edge
REAR, DECK, COWL, NOSE = (0.0, (0.46, 0.40)), (0.22, (0.46, 0.42)), (1.62, (0.46, 0.42)), \
                         (LENGTH, (0.47, 0.27))
ROOF_HALF, ROOF_Y, ROOF_Z = 0.33, 0.60, (0.95, 1.28)
WHEELS_Z, WHEEL_R = (0.42, 1.83), 0.17

EYE_HEIGHT = 0.80      # camera height above the road, in car widths (roof is 0.60)
EYE_DISTANCE = 3.0     # camera distance behind the rear bumper


def draw_car(cv, fl, s, sg, distance=1.6, lane=0.40, width=0.62):
    """Draw the car on the road of Floor `fl`.

    cv is synthgen's Canvas, sg the synthgen module (for its colours and
    helpers). distance (of the rear bumper), lane and width are in the
    floor's world units: the road is 1.8 wide, and distance 1 is the bottom
    edge of the picture.
    """
    hexc, lerp_col = sg.hexc, sg.lerp_col
    x_road = fl.xr(distance) + lane
    cx, by = fl.proj(x_road, distance, 0)     # where the rear bumper meets the road
    U = width * fl.F / distance               # car width in pixels

    # Turn a little with the road, and show a bit of the flank that faces us
    yaw = 0.5 * math.atan2(fl.xr(distance + 0.6) - fl.xr(distance - 0.2), 0.8)
    yaw += 0.3 * math.atan2(x_road, distance)
    yaw = max(-0.2, min(0.2, yaw))
    cos, sin = math.cos(yaw), math.sin(yaw)

    def view(p):
        """Model point -> (x, y, depth) seen from the eye behind the car."""
        x, y, z = p
        return x * cos + z * sin, y, EYE_DISTANCE - x * sin + z * cos

    def screen(p):
        x, y, d = view(p)
        k = EYE_DISTANCE / d
        return cx + U * x * k, by - U * EYE_HEIGHT - U * (y - EYE_HEIGHT) * k

    def depth(pts):
        vs = [view(p) for p in pts]
        n = len(vs)
        return math.hypot(sum(v[0] for v in vs) / n, sum(v[1] for v in vs) / n - EYE_HEIGHT,
                          sum(v[2] for v in vs) / n)

    def path(pts, close=True):
        sp = [screen(p) for p in pts]

        def draw(c):
            c.move_to(*sp[0])
            for q in sp[1:]:
                c.line_to(*q)
            if close:
                c.close_path()
        return draw

    def neon(pts):
        """Edge colour by height: pink low on the body, cyan at the roof."""
        h = sum(p[1] for p in pts) / len(pts)
        return lerp_col(sg.PINK, sg.CYAN, min(1.0, max(0.0, (h - 0.12) / 0.45)))

    mix = lambda a, b, t: tuple(a[i] + (b[i] - a[i]) * t for i in range(3))
    top = lambda sec, sx: (sx * sec[1][0], sec[1][1], sec[0])       # top edge of a section
    belt = lambda sec, sx: (sx * 0.5, min(BELT, sec[1][1] - 0.03), sec[0])
    low = lambda sec, sx: (sx * 0.5, BOTTOM, sec[0])
    roof = lambda i, sx: (sx * ROOF_HALF, ROOF_Y, ROOF_Z[i])
    line = lambda *pts: ("line", list(pts), None)

    faces = []   # (corner points, things drawn on the face)

    # Rear panel: lamp grid, number plate, bumper lines
    rear = []
    lamps = [((1.0, 0.62, 0.15), 0.8), ((1.0, 0.12, 0.25), 1.0),
             ((1.0, 0.12, 0.25), 1.0), ((0.75, 0.7, 0.8), 0.35)]
    cw, ch, gap = 0.07, 0.05, 0.01
    for sx in (-1, 1):
        for col, (colr, a) in enumerate(lamps):
            xo = 0.445 - col * (cw + gap)
            xa, xb = sorted((sx * xo, sx * (xo - cw)))
            for row in range(2):
                ya = 0.265 + row * (ch + gap)
                rear.append(("lamp", [(xa, ya, 0), (xb, ya, 0), (xb, ya + ch, 0), (xa, ya + ch, 0)],
                             (*colr, a)))
    rear.append(line((-0.1, 0.275, 0), (0.1, 0.275, 0), (0.1, 0.365, 0), (-0.1, 0.365, 0),
                     (-0.1, 0.275, 0)))
    rear.append(line((-0.5, 0.235, 0), (0.5, 0.235, 0)))
    rear.append(line((-0.5, 0.185, 0), (0.5, 0.185, 0)))
    faces.append(([low(REAR, -1), belt(REAR, -1), top(REAR, -1), top(REAR, 1), belt(REAR, 1),
                   low(REAR, 1)], rear))

    def across(a, b, details=()):
        faces.append(([a(-1), a(1), b(1), b(-1)], list(details)))

    def ribs(a, b, n):      # lines running the length of a panel
        return [line(mix(a(-1), a(1), k / (n + 1)), mix(b(-1), b(1), k / (n + 1)))
                for k in range(1, n + 1)]

    t = lambda sec: (lambda sx: top(sec, sx))
    r = lambda i: (lambda sx: roof(i, sx))
    across(t(REAR), t(DECK))
    across(t(DECK), r(0), [line(mix(top(DECK, -1), roof(0, -1), k / 7),
                                mix(top(DECK, 1), roof(0, 1), k / 7)) for k in range(1, 7)])
    across(r(0), r(1), ribs(r(0), r(1), 1))
    across(r(1), t(COWL))
    across(t(COWL), t(NOSE), ribs(t(COWL), t(NOSE), 3))
    faces.append(([low(NOSE, -1), belt(NOSE, -1), top(NOSE, -1), top(NOSE, 1), belt(NOSE, 1),
                   low(NOSE, 1)], []))

    for sx in (-1, 1):
        # Side window, the shoulder below it, and the flat flank with door lines
        faces.append(([top(DECK, sx), roof(0, sx), roof(1, sx), top(COWL, sx)],
                      [line(mix(roof(0, sx), roof(1, sx), 0.6), mix(top(DECK, sx), top(COWL, sx), 0.6))]))
        faces.append(([belt(REAR, sx), top(REAR, sx), top(DECK, sx), top(COWL, sx), top(NOSE, sx),
                       belt(NOSE, sx)], []))
        faces.append(([low(REAR, sx), belt(REAR, sx), belt(NOSE, sx), low(NOSE, sx)],
                      [line((sx * 0.5, BELT, 1.06), (sx * 0.5, BOTTOM, 1.06)),
                       line((sx * 0.5, BELT, 1.6), (sx * 0.5, BOTTOM, 1.6))]))
        # Wheels: the tyre seen from behind, and the rim on the flank
        for i, wz in enumerate(WHEELS_Z):
            tz = wz - 0.12 if i == 0 else wz
            faces.append(([(sx * 0.30, 0, tz), (sx * 0.52, 0, tz), (sx * 0.52, 2 * WHEEL_R, tz),
                           (sx * 0.30, 2 * WHEEL_R, tz)],
                          [line((sx * 0.37, 0, tz), (sx * 0.37, BOTTOM, tz)),
                           line((sx * 0.45, 0, tz), (sx * 0.45, BOTTOM, tz))]))
            circle = lambda k, n, f=1.0: (sx * 0.52, WHEEL_R + f * WHEEL_R * math.sin(2 * math.pi * k / n),
                                          wz + f * WHEEL_R * math.cos(2 * math.pi * k / n))
            faces.append(([circle(k, 16) for k in range(16)],
                          [line(*[circle(k, 10, 0.55) for k in range(11)])]))

    # Shadow under the car, and the taillights' glow on the road behind it
    cv.fill(path([(-0.56, 0, -0.04), (0.56, 0, -0.04), (0.56, 0, LENGTH), (-0.56, 0, LENGTH)]),
            (0, 0, 0, 0.7), glow=None)
    rx, ry = 0.7 * U, 0.22 * U
    refl = cairo.RadialGradient(0, 0, 0, 0, 0, 1)
    refl.set_matrix(cairo.Matrix(xx=1 / rx, yy=1 / ry, x0=-cx / rx, y0=-by / ry))
    refl.add_color_stop_rgba(0, 1.0, 0.2, 0.3, 0.34)
    refl.add_color_stop_rgba(0.6, 1.0, 0.2, 0.3, 0.1)
    refl.add_color_stop_rgba(1, 1.0, 0.2, 0.3, 0.0)
    cv.fill(lambda c: c.rectangle(cx - rx, by - 0.08 * U, 2 * rx, ry + 0.08 * U), refl, glow=refl)

    # Painter's algorithm: far faces first; each dark face hides what is behind it
    line_w = 2.6 * s
    for pts, details in sorted(faces, key=lambda f: -depth(f[0])):
        cv.fill(path(pts), hexc("#0a0616"))
        cv.stroke(path(pts), (*neon(pts), 0.95), line_w, glow_mult=3, glow_alpha=0.7)
        for kind, dpts, colr in details:
            if kind == "lamp":
                cv.fill(path(dpts), colr, glow=(*colr[:3], colr[3] * 0.9))
            else:
                cv.stroke(path(dpts, close=False), (*neon(dpts), 0.55), line_w * 0.65,
                          glow_mult=3, glow_alpha=0.3)
