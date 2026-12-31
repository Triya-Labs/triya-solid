# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
"""Original drawings for Triya's icon masters, on the 64 grid.

Drawn from the commands' meaning (what a sketch tool makes, what a weld joint looks like in
section, where a datum plane sits), in Triya's line style: geometry being made in the accent
(`a3`, recoloured per workspace by the palette's accents), existing geometry in `line`, faces
in the passive (`p1`..`p3`) or active (`a1`) fills, guides in `guide`. Nothing here is traced
from another product's artwork.
"""
import math

from vocab import P, C, T, El, badge

# ---- primitives -------------------------------------------------------------------------------


def n(v):
    return ('%.2f' % v).rstrip('0').rstrip('.')


def pts(*p):
    return ' '.join('%s %s' % (n(x), n(y)) for x, y in p)


def poly(points, close=False, stroke='line', fill=None, width=None):
    d = 'M' + pts(points[0]) + ''.join('L' + pts(q) for q in points[1:]) + ('Z' if close else '')
    return P(d, stroke=stroke, fill=fill, width=width)


def line(x1, y1, x2, y2, stroke='line', width=None):
    return poly([(x1, y1), (x2, y2)], stroke=stroke, width=width)


def dashed(x1, y1, x2, y2, dash=5.0, gap=4.5, stroke='guide', width=None):
    L = math.hypot(x2 - x1, y2 - y1)
    if L == 0:
        return []
    ux, uy = (x2 - x1) / L, (y2 - y1) / L
    d, t = '', 0.0
    while t < L:
        e = min(t + dash, L)
        d += 'M%s %sL%s %s' % (n(x1 + ux * t), n(y1 + uy * t), n(x1 + ux * e), n(y1 + uy * e))
        t = e + gap
    return [P(d, stroke=stroke, width=width)]


def dot(x, y, r=3.6, role='a3'):
    return C(x, y, r, stroke=None, fill=role)


def ring(x, y, r=3.4, role='a3', width=2.6):
    """An open point marker: a gap-filled disc with an outline."""
    return C(x, y, r, stroke=role, fill='gap', width=width)


def arc(cx, cy, r, a0, a1, stroke='line', width=None, fill=None):
    """Circular arc from angle a0 to a1 (degrees, y down, counter-clockwise on screen = negative)."""
    x0, y0 = cx + r * math.cos(math.radians(a0)), cy + r * math.sin(math.radians(a0))
    x1, y1 = cx + r * math.cos(math.radians(a1)), cy + r * math.sin(math.radians(a1))
    large = 1 if abs(a1 - a0) % 360 > 180 else 0
    sweep = 1 if a1 > a0 else 0
    return P('M%s %sA%s %s 0 %d %d %s %s' % (n(x0), n(y0), n(r), n(r), large, sweep, n(x1), n(y1)), stroke=stroke, fill=fill, width=width)


def circle(cx, cy, r, stroke='line', fill=None, width=None):
    return C(cx, cy, r, stroke=stroke, fill=fill, width=width)


def ellipse(cx, cy, rx, ry, stroke='line', fill=None, width=None):
    return P('M%s %sA%s %s 0 0 1 %s %sA%s %s 0 0 1 %s %sZ' % (n(cx - rx), n(cy), n(rx), n(ry), n(cx + rx), n(cy), n(rx), n(ry), n(cx - rx), n(cy)),
             stroke=stroke, fill=fill, width=width)


def rrect(x, y, w, h, r, stroke='line', fill=None, width=None):
    d = 'M%s %sL%s %sA%s %s 0 0 1 %s %sL%s %sA%s %s 0 0 1 %s %sL%s %sA%s %s 0 0 1 %s %sL%s %sA%s %s 0 0 1 %s %sZ' % (
        n(x + r), n(y), n(x + w - r), n(y), n(r), n(r), n(x + w), n(y + r), n(x + w), n(y + h - r), n(r), n(r), n(x + w - r), n(y + h),
        n(x + r), n(y + h), n(r), n(r), n(x), n(y + h - r), n(x), n(y + r), n(r), n(r), n(x + r), n(y))
    return P(d, stroke=stroke, fill=fill, width=width)


def arrow_head(x, y, ang, size=7.0, stroke='a3', width=None):
    """Open chevron arrow head at (x, y) pointing along `ang` degrees."""
    a = math.radians(ang)
    l = (x - size * math.cos(a - 0.6), y - size * math.sin(a - 0.6))
    r = (x - size * math.cos(a + 0.6), y - size * math.sin(a + 0.6))
    return poly([l, (x, y), r], stroke=stroke, width=width)


def arrow(x1, y1, x2, y2, stroke='a3', size=7.0, width=None):
    ang = math.degrees(math.atan2(y2 - y1, x2 - x1))
    return [line(x1, y1, x2, y2, stroke, width), arrow_head(x2, y2, ang, size, stroke, width)]


def curved_arrow(cx, cy, r, a0, a1, stroke='a3', size=7.0, width=None):
    """Arc from a0 to a1 with a head at a1."""
    out = [arc(cx, cy, r, a0, a1, stroke, width)]
    x1, y1 = cx + r * math.cos(math.radians(a1)), cy + r * math.sin(math.radians(a1))
    tangent = a1 + (90 if a1 > a0 else -90)
    out.append(arrow_head(x1, y1, tangent, size, stroke, width))
    return out


# ---- isometric -------------------------------------------------------------------------------

K = 0.866


def iso(x, y, z, k=1.0, ox=32.0, oy=32.0):
    """x to the lower right, y to the lower left, z up."""
    return (ox + (x - y) * K * k, oy + (x + y) * 0.5 * k - z * k)


def iso_poly(points3, k=1.0, ox=32.0, oy=32.0, **kw):
    return poly([iso(*p, k=k, ox=ox, oy=oy) for p in points3], **kw)


def block(x0, y0, z0, x1, y1, z1, k=1.0, ox=32.0, oy=32.0, top='p1', left='p2', right='p3', stroke='line', width=None):
    """A box: its three visible faces filled, outlined."""
    f = lambda *p: iso(*p, k=k, ox=ox, oy=oy)
    topf = [f(x0, y0, z1), f(x1, y0, z1), f(x1, y1, z1), f(x0, y1, z1)]
    leftf = [f(x0, y1, z0), f(x1, y1, z0), f(x1, y1, z1), f(x0, y1, z1)]
    rightf = [f(x1, y0, z0), f(x1, y1, z0), f(x1, y1, z1), f(x1, y0, z1)]
    out = []
    for face, role in ((topf, top), (leftf, left), (rightf, right)):
        out.append(poly(face, close=True, stroke=None, fill=role))
    for face in (topf, leftf, rightf):
        out.append(poly(face, close=True, stroke=stroke, width=width))
    return out


def plane_sheet(cx=32.0, cy=36.0, s=20.0, role='a3', fill='a1', width=None, z=0.0):
    """A datum plane lying flat (isometric square)."""
    q = [iso(-s, -s, z, 1, cx, cy), iso(s, -s, z, 1, cx, cy), iso(s, s, z, 1, cx, cy), iso(-s, s, z, 1, cx, cy)]
    return [poly(q, close=True, stroke=role, fill=fill, width=width)]


def plane_upright(cx=32.0, cy=32.0, s=18.0, role='a3', fill='a1', width=None):
    """A datum plane standing (in the iso x-z plane)."""
    q = [iso(-s, 0, -s, 1, cx, cy), iso(s, 0, -s, 1, cx, cy), iso(s, 0, s, 1, cx, cy), iso(-s, 0, s, 1, cx, cy)]
    return [poly(q, close=True, stroke=role, fill=fill, width=width)]


def cylinder_shape(cx, top, bottom, rx, ry, fill='p1', stroke='line', top_fill='p2', width=None):
    side = P('M%s %sL%s %sA%s %s 0 0 0 %s %sL%s %sA%s %s 0 0 1 %s %sZ' % (
        n(cx - rx), n(top), n(cx - rx), n(bottom), n(rx), n(ry), n(cx + rx), n(bottom), n(cx + rx), n(top), n(rx), n(ry), n(cx - rx), n(top)),
        stroke=None, fill=fill)
    out = [side, ellipse(cx, top, rx, ry, stroke=None, fill=top_fill)]
    out.append(P('M%s %sL%s %sA%s %s 0 0 0 %s %sL%s %s' % (n(cx - rx), n(top), n(cx - rx), n(bottom), n(rx), n(ry), n(cx + rx), n(bottom), n(cx + rx), n(top)),
                 stroke=stroke, width=width))
    out.append(ellipse(cx, top, rx, ry, stroke=stroke, width=width))
    return out


# ---- sketch: curves ---------------------------------------------------------------------------
# Made geometry in the accent, its defining picks as dots (filled) or rings (open), references and
# construction in `guide`.

def line_():
    return [line(12, 50, 52, 14, 'a3'), ring(12, 50), ring(52, 14)]


def line_mid():
    return [line(10, 52, 54, 12, 'a3'), dot(32, 32, 4.2, 'line'), ring(10, 52), ring(54, 12)]


def infinite():
    return dashed(4, 58, 12, 50.8, 4, 3, 'a3') + [line(14, 49, 50, 15, 'a3')] + dashed(52, 13.2, 60, 6, 4, 3, 'a3') + [ring(22, 41.5), ring(42, 22.5)]


def normal():
    return [arc(32, 62, 34, 205, 335, 'line'), line(32, 28, 32, 6, 'a3'), arrow_head(32, 6, -90, 7), dot(32, 28, 3.6, 'line'),
            poly([(32, 34.5), (38, 34.5), (38, 28.5)], stroke='guide', width=2.6)]


def centerline():
    segs = [(4, 60, 18, 46), (24, 40, 28, 36), (34, 30, 48, 16), (54, 10, 60, 4)]
    return [line(*s, stroke='a3') for s in segs]


def construction():
    return dashed(8, 54, 56, 10, 7, 5, 'a3') + [ring(8, 54), ring(56, 10)]


def construction_line():
    return dashed(2, 60, 62, 4, 6, 4, 'a3') + [ring(20, 43.2), ring(44, 20.8)]


def construction_line_horizontal():
    return dashed(2, 32, 62, 32, 6, 4, 'a3') + [ring(32, 32)] + [line(14, 46, 50, 46, 'guide', 2.6)]


def construction_line_vertical():
    return dashed(32, 2, 32, 62, 6, 4, 'a3') + [ring(32, 32)] + [line(46, 14, 46, 50, 'guide', 2.6)]


def construction_line_angle():
    return [line(8, 52, 58, 52, 'line')] + dashed(8, 52, 54, 6, 6, 4, 'a3') + [arc(8, 52, 22, -45, 0, 'guide', 2.8), ring(8, 52)]


def construction_line_parallel():
    return [line(8, 46, 46, 8, 'line')] + dashed(18, 62, 62, 18, 6, 4, 'a3') + [ring(40, 40)]


def construction_line_perpendicular():
    return [line(6, 44, 58, 44, 'line')] + dashed(32, 4, 32, 60, 6, 4, 'a3') + [poly([(32, 36), (40, 36), (40, 44)], stroke='guide', width=2.8), ring(32, 20)]


def construction_line_bisector():
    return [line(8, 54, 58, 54, 'line'), line(8, 54, 40, 10, 'line')] + dashed(8, 54, 60, 26, 6, 4, 'a3') + [arc(8, 54, 18, -54, -28, 'guide', 2.6), arc(8, 54, 24, -28, 0, 'guide', 2.6)]


def construction_line_tangent_at():
    return [circle(26, 38, 16, 'line')] + dashed(4, 8.6, 62, 39.4, 6, 4, 'a3') + [dot(33.6, 23.6, 4, 'a3')]


def construction_line_tangent_external():
    # tangent from an outside point P to a circle
    cx, cy, r = 38, 38, 14
    px, py = 6, 10
    d = math.hypot(cx - px, cy - py)
    ang = math.atan2(cy - py, cx - px) - math.asin(r / d)
    ex, ey = px + 60 * math.cos(ang), py + 60 * math.sin(ang)
    return [circle(cx, cy, r, 'line')] + dashed(px, py, ex, ey, 6, 4, 'a3') + [ring(px, py)]


def construction_line_tangent_two():
    return [circle(18, 40, 10, 'line'), circle(46, 32, 13, 'line')] + dashed(2, 27.5, 62, 15.5, 6, 4, 'a3')


def arc3():
    return [arc(32, 40, 22, 180, 360, 'a3'), ring(10, 40), ring(32, 18), ring(54, 40)]


def arc_center():
    return [arc(30, 40, 22, 200, 320, 'a3'), dot(30, 40, 3.6, 'line')] + dashed(30, 40, 9.3, 32.5, 4, 3, 'guide', 2.6) + [ring(9.3, 32.5), ring(46.9, 25.9)]


def arc_tangent():
    return [line(6, 50, 30, 50, 'line'), arc(30, 34, 16, 90, -60, 'a3'), dot(30, 50, 3.6, 'line'), ring(38, 20.1)]


def circle_():
    return [circle(32, 32, 22, 'a3'), dot(32, 32, 3.6, 'line')] + dashed(32, 32, 47.6, 16.4, 4, 3, 'guide', 2.6) + [ring(47.6, 16.4)]


def circle2():
    return [circle(32, 32, 22, 'a3')] + dashed(14, 45, 50, 19, 4, 3, 'guide', 2.6) + [ring(14, 45), ring(50, 19)]


def circle3():
    return [circle(32, 32, 22, 'a3'), ring(10, 32), ring(43, 13), ring(43, 51)]


def circle_tt():
    return [line(4, 54, 60, 54, 'line'), line(6, 8, 6, 60, 'line'), circle(28, 32, 22, 'a3'), dot(28, 54, 3.4, 'line'), dot(6, 32, 3.4, 'line')]


def circle_ttt():
    return [line(2, 56, 62, 56, 'line'), line(6, 60, 34, 4, 'line'), line(58, 60, 30, 4, 'line'), circle(32, 40, 14.6, 'a3')]


def ellipse_():
    return [ellipse(32, 32, 26, 15, 'a3'), dot(32, 32, 3.4, 'line')] + dashed(32, 32, 58, 32, 4, 3, 'guide', 2.6) + dashed(32, 32, 32, 17, 4, 3, 'guide', 2.6)


def conic():
    return [line(8, 52, 32, 10, 'guide', 2.6), line(32, 10, 56, 52, 'guide', 2.6), P('M8 52Q32 10 56 52', 'a3'), ring(8, 52), ring(56, 52), dot(32, 10, 3.2, 'guide'), ring(32, 29.5)]


def rect():
    return [poly([(10, 17), (54, 17), (54, 49), (10, 49)], True, 'a3'), ring(10, 49), ring(54, 17)]


def rect3():
    a, b, c = (8, 38), (36, 10), (56, 30)
    d = (a[0] + c[0] - b[0], a[1] + c[1] - b[1])
    return [poly([a, b, c, d], True, 'a3'), ring(*a), ring(*b), ring(*c)]


def rect_center():
    return [poly([(8, 14), (56, 14), (56, 50), (8, 50)], True, 'a3'), dot(32, 32, 3.4, 'line')] + dashed(32, 32, 56, 50, 4, 3, 'guide', 2.6) + [ring(56, 50)]


def rect_edge_center():
    return [poly([(8, 14), (56, 14), (56, 50), (8, 50)], True, 'a3'), ring(32, 50), ring(56, 14)]


def rect_rounded():
    return [rrect(8, 14, 48, 36, 10, 'a3')]


def _ngon(cx, cy, r, k, rot=-90):
    return [(cx + r * math.cos(math.radians(rot + 360 * i / k)), cy + r * math.sin(math.radians(rot + 360 * i / k))) for i in range(k)]


def polygon_():
    p = _ngon(32, 32, 23, 6, 0)
    return [poly(p, True, 'a3'), dot(32, 32, 3.4, 'line')] + dashed(32, 32, p[0][0], p[0][1], 4, 3, 'guide', 2.6)


def polygon_circumscribed():
    p = _ngon(32, 32, 26, 6, 0)
    return [circle(32, 32, 22.5, 'guide', width=2.6), poly(p, True, 'a3'), dot(32, 32, 3.4, 'line')]


def polygon_edge():
    p = _ngon(32, 34, 24, 6, 0)
    return [poly(p, True, 'a3'), ring(*p[1]), ring(*p[2])]


def slot():
    return [P('M20 20L44 20A12 12 0 0 1 44 44L20 44A12 12 0 0 1 20 20Z', 'a3'), dot(20, 32, 3.2, 'line'), dot(44, 32, 3.2, 'line')] + dashed(20, 32, 44, 32, 4, 3, 'guide', 2.6)


def slot_center():
    return [P('M18 20L46 20A12 12 0 0 1 46 44L18 44A12 12 0 0 1 18 20Z', 'a3'), ring(32, 32), dot(46, 32, 3.2, 'line')] + dashed(18, 32, 28, 32, 4, 3, 'guide', 2.6)


def slot_overall():
    return [P('M18 22L46 22A10 10 0 0 1 46 42L18 42A10 10 0 0 1 18 22Z', 'a3'), ring(8, 32), ring(56, 32)]


def arc_slot():
    return [P('M9.3 41.6A24 24 0 0 1 54.7 41.6A7 7 0 0 1 41.4 46A10 10 0 0 0 22.6 46A7 7 0 0 1 9.3 41.6Z', 'a3'), ring(16, 43.8), ring(48, 43.8)]


def arc_slot_center():
    return arc_slot()[:1] + [dot(32, 50, 3.4, 'line')] + dashed(32, 50, 16, 43.8, 4, 3, 'guide', 2.6) + [ring(16, 43.8), ring(48, 43.8)]


def spline():
    return [P('M6 46C16 10 30 10 34 32C38 54 52 52 58 20', 'a3'), ring(6, 46), ring(22, 18), ring(36, 40), ring(58, 20)]


def spline_cv():
    return [poly([(6, 50), (16, 12), (40, 54), (58, 14)], stroke='guide', width=2.6), P('M6 50C14 24 24 28 28 34C32 40 46 42 58 14', 'a3'),
            dot(16, 12, 3.4, 'guide'), dot(40, 54, 3.4, 'guide'), ring(6, 50), ring(58, 14)]


def equation_curve():
    return [line(6, 52, 58, 52, 'line', 2.8), line(10, 58, 10, 6, 'line', 2.8), P('M10 44C20 44 22 14 32 14C42 14 44 40 56 40', 'a3')]


def blend():
    return [line(4, 44, 22, 44, 'line'), line(42, 20, 60, 20, 'line'), P('M22 44C34 44 30 20 42 20', 'a3'), dot(22, 44, 3.4, 'line'), dot(42, 20, 3.4, 'line')]


def point_():
    return [line(20, 32, 44, 32, 'guide', 2.6), line(32, 20, 32, 44, 'guide', 2.6), ring(32, 32, 7, 'a3', 4)]


def sketch_fillet():
    return [P('M10 54L10 34A20 20 0 0 1 30 14L54 14', 'a3')] + dashed(10, 30, 10, 14, 3.5, 3, 'guide', 2.6) + dashed(14, 14, 30, 14, 3.5, 3, 'guide', 2.6)


def sketch_chamfer():
    return [poly([(10, 54), (10, 30), (26, 14), (54, 14)], stroke='a3')] + dashed(10, 26, 10, 14, 3.5, 3, 'guide', 2.6) + dashed(14, 14, 22, 14, 3.5, 3, 'guide', 2.6)


def sketch_chamfer_angle():
    return sketch_chamfer() + [arc(26, 14, 10, 90, 135, 'guide', 2.6)]


def sketch_chamfer_two_distances():
    return [poly([(10, 54), (10, 34), (30, 14), (54, 14)], stroke='a3'), line(4, 34, 4, 14, 'guide', 2.6), line(10, 6, 30, 6, 'guide', 2.6)]


def sketch_mirror():
    return dashed(32, 4, 32, 60, 5, 4, 'guide') + [poly([(26, 14), (8, 22), (14, 46), (26, 50)], stroke='line'), poly([(38, 14), (56, 22), (50, 46), (38, 50)], stroke='a3')]


def trim():
    return [line(8, 32, 56, 32, 'line'), line(22, 10, 22, 54, 'line')] + dashed(22, 32, 56, 32, 4, 3.5, 'guide', 2.6) + [line(42, 14, 52, 24, 'a3'), line(52, 14, 42, 24, 'a3')]


def extend():
    return [line(48, 8, 48, 56, 'line'), line(8, 32, 28, 32, 'line'), line(28, 32, 48, 32, 'a3'), arrow_head(48, 32, 0, 7), dot(8, 32, 3.4, 'line')]


def break_():
    return [line(6, 32, 26, 32, 'line'), line(38, 32, 58, 32, 'a3'), line(26, 22, 38, 42, 'guide', 2.8), dot(26, 32, 3.4, 'line'), dot(38, 32, 3.4, 'a3')]


def offset():
    return [P('M8 52L8 30C8 18 18 12 30 12L56 12', 'line'), P('M20 52L20 30C20 26 24 24 30 24L56 24', 'a3')] + arrow(8, 38, 18, 38, 'guide', 5, 2.6)


def project():
    return block(-14, -14, 0, 14, 14, 10, 0.9, 32, 22) + plane_sheet(32, 48, 18, 'a3', 'a1') + [line(32, 36, 32, 44, 'a3'), arrow_head(32, 46, 90, 6)]


def include():
    return block(-12, -12, 0, 12, 12, 12, 0.9, 32, 20) + [P('M10 52L54 52', 'a3'), dot(10, 52, 3.4), dot(54, 52, 3.4)] + dashed(14, 30, 14, 48, 3.5, 3, 'guide', 2.6) + dashed(50, 30, 50, 48, 3.5, 3, 'guide', 2.6)


def merge_lines():
    return [line(6, 22, 28, 22, 'line'), line(36, 22, 58, 22, 'line'), line(6, 46, 58, 46, 'a3')] + arrow(32, 28, 32, 39, 'guide', 5, 2.6)


def dimension():
    return [line(10, 8, 10, 32, 'line', 2.6), line(54, 8, 54, 32, 'line', 2.6), line(10, 20, 54, 20, 'a3'), arrow_head(10, 20, 180, 6.5), arrow_head(54, 20, 0, 6.5),
            poly([(10, 50), (54, 50)], stroke='line')]


def airfoil():
    return [P('M6 34C14 20 40 18 58 32C40 38 16 42 6 34Z', 'a3', 'a1'), line(6, 34, 58, 32, 'guide', 2.4)]


def fit_section():
    return [P('M6 44C18 8 40 8 58 36', 'a3')] + [dot(x, y, 2.6, 'line') for x, y in ((8, 37), (14, 26), (22, 18), (32, 15), (42, 17), (50, 23), (57, 33))]


def text_():
    return T('typography', acc=(0, 1, 2, 3, 4))


def sketch():
    return plane_sheet(32, 38, 21, 'line', 'p1') + [P('M18 40C22 28 30 24 36 32C40 38 46 36 48 30', 'a3'), dot(18, 40, 3.2), dot(48, 30, 3.2)]


def sketch3d():
    return [line(12, 52, 12, 22, 'guide', 2.6), line(12, 52, 40, 60, 'guide', 2.6), line(12, 52, 4, 58, 'guide', 2.6),
            P('M12 40C20 14 40 10 44 26C48 42 56 40 58 30', 'a3'), dot(12, 40, 3.2), dot(58, 30, 3.2)]


# ---- sketch constraints (accent: constraint) --------------------------------------------------

def c_coincident():
    return [line(8, 50, 32, 30, 'line'), line(32, 30, 58, 40, 'line'), C(32, 30, 7, 'a3', 'gap'), dot(32, 30, 3.2)]


def c_collinear():
    return [line(6, 50, 26, 36, 'line'), line(38, 28, 58, 14, 'line')] + dashed(6, 50, 58, 14, 4, 4, 'a3', 2.8)


def c_concentric():
    return [circle(32, 32, 24, 'line'), circle(32, 32, 12, 'line'), dot(32, 32, 4.2)]


def c_equal():
    return [line(14, 24, 50, 24, 'a3', 5.5), line(14, 40, 50, 40, 'a3', 5.5)]


def c_fix():
    return [line(32, 8, 32, 34, 'a3'), line(16, 34, 48, 34, 'a3'), line(16, 34, 10, 44, 'a3'), line(26, 34, 20, 44, 'a3'), line(36, 34, 30, 44, 'a3'),
            line(46, 34, 40, 44, 'a3'), line(10, 54, 54, 54, 'line')]


def c_group():
    """A sketch group: a line and a circle inside a dashed frame."""
    frame = dashed(6, 10, 58, 10, 5, 4, 'a3', 2.8) + dashed(58, 10, 58, 54, 5, 4, 'a3', 2.8) + dashed(58, 54, 6, 54, 5, 4, 'a3', 2.8) + \
        dashed(6, 54, 6, 10, 5, 4, 'a3', 2.8)
    return frame + [line(14, 44, 30, 20, 'line'), circle(42, 36, 9, 'line')]


def c_horizontal():
    return [line(8, 40, 56, 40, 'line'), poly([(22, 14), (22, 30)], stroke='a3'), poly([(42, 14), (42, 30)], stroke='a3'), line(22, 22, 42, 22, 'a3')]


def c_vertical():
    return [line(16, 8, 16, 56, 'line'), poly([(30, 18), (39, 46), (48, 18)], stroke='a3')]


def c_hv():
    return [line(6, 56, 34, 56, 'line'), line(6, 56, 6, 28, 'line'), line(30, 8, 30, 24, 'a3'), line(46, 8, 46, 24, 'a3'), line(30, 16, 46, 16, 'a3'),
            poly([(38, 32), (46, 56), (54, 32)], stroke='a3')]


def c_midpoint():
    return [line(6, 44, 58, 44, 'line'), poly([(32, 36), (40, 50), (24, 50)], True, 'a3', 'gap'), dot(6, 44, 3.2, 'line'), dot(58, 44, 3.2, 'line')]


def c_parallel():
    return [line(8, 50, 34, 14, 'line'), line(30, 50, 56, 14, 'line'), line(42, 52, 52, 38, 'a3', 4.2), line(50, 54, 60, 40, 'a3', 4.2)]


def c_perpendicular():
    return [line(6, 52, 58, 52, 'line'), line(24, 52, 24, 8, 'line'), poly([(24, 38), (38, 38), (38, 52)], stroke='a3')]


def c_pierce():
    return plane_sheet(32, 40, 18, 'line', 'p1') + [P('M14 8C24 18 30 30 32 40', 'a3'), P('M34 48C35 52 36 56 38 60', 'a3'), dot(32, 40, 4)]


def c_polygon():
    p = _ngon(32, 32, 23, 6, 0)
    return [poly(p, True, 'line')] + [dot(x, y, 3.4) for x, y in p]


def c_smooth():
    return [P('M6 48C18 48 26 40 32 32C38 24 46 16 58 16', 'line')] + [line(x, y, x + dx, y + dy, 'a3', 2.6) for x, y, dx, dy in
                                                                     ((14, 46.5, -2, -9), (24, 41.5, -6, -9), (32, 32, -8, -6), (40, 22.6, -8, -2), (50, 17.2, -3, -9))] + \
        [P('M12 37.5C17 32 22 26 24 23C28 18 34 18 39 21', 'a3', width=2.6)]


def c_symmetry():
    return dashed(32, 4, 32, 60, 4.5, 3.5, 'guide', 2.8) + [dot(14, 32, 4.2, 'line'), dot(50, 32, 4.2, 'line'), arrow_head(22, 32, 180, 6, 'a3'), arrow_head(42, 32, 0, 6, 'a3')]


def c_tangent():
    return [circle(28, 36, 18, 'line'), line(4, 18, 58, 18, 'a3'), dot(28, 18, 3.6)]


def constrain():
    return [line(6, 48, 40, 48, 'line'), line(40, 48, 40, 14, 'line'), poly([(32, 48), (32, 40), (40, 40)], stroke='a3'), circle(40, 14, 6, 'a3', 'gap'), dot(40, 48, 3.6)]


def auto_constrain():
    return constrain() + badge('sparkles', 'tl', 'a3', 30)


# ---- datums: planes, axes, points --------------------------------------------------------------

def plane():
    return plane_sheet(32, 34, 20)


def plane_angle():
    base = plane_sheet(32, 42, 18, 'line', 'p1')
    tilt = [poly([iso(-14, 0, 0, 1, 32, 42), iso(14, 0, 0, 1, 32, 42), (iso(14, 0, 0, 1, 32, 42)[0] + 10, 14), (iso(-14, 0, 0, 1, 32, 42)[0] + 10, 14 + 14)], True, 'a3', 'a1')]
    return base + tilt + [arc(20, 49, 12, -80, -30, 'guide', 2.6)]


def plane_midplane():
    top = [iso(-16, -16, 0, 1, 32, 16), iso(16, -16, 0, 1, 32, 16), iso(16, 16, 0, 1, 32, 16), iso(-16, 16, 0, 1, 32, 16)]
    return plane_sheet(32, 52, 16, 'line', 'p1') + plane_sheet(32, 34, 16, 'a3', 'a1') + [poly(top, True, 'line', None)]


def plane_perpendicular():
    return [P('M6 52C18 52 30 46 40 34', 'line')] + plane_upright(44, 28, 14) + [dot(40, 34, 3.6, 'line')]


def plane_tangent():
    return cylinder_shape(26, 18, 50, 14, 6) + [poly([(38, 10), (54, 18), (54, 52), (38, 44)], True, 'a3', 'a1')]


def plane_three_points():
    return plane_sheet(32, 36, 20) + [dot(*iso(-12, -12, 0, 1, 32, 36), 4, 'line'), dot(*iso(12, -6, 0, 1, 32, 36), 4, 'line'), dot(*iso(0, 12, 0, 1, 32, 36), 4, 'line')]


def plane_two_edges():
    return plane_sheet(32, 36, 20) + [iso_poly([(-20, -20, 0), (20, -20, 0)], 1, 32, 36, stroke='line', width=5.6), iso_poly([(-20, 20, 0), (20, 20, 0)], 1, 32, 36, stroke='line', width=5.6)]


def plane_axis_point():
    return plane_sheet(32, 38, 20) + [line(*iso(-24, 0, 0, 1, 32, 38), *iso(24, 0, 0, 1, 32, 38), 'line'), dot(*iso(0, 14, 0, 1, 32, 38), 4, 'line')]


def plane_along_path():
    return [P('M4 54C20 54 30 40 34 30C38 20 46 10 60 10', 'line')] + plane_upright(36, 30, 12) + [dot(36, 26, 3.4, 'line')]


def plane_square_to_line():
    return [line(6, 56, 58, 8, 'line')] + [poly([(14, 14), (38, 8), (50, 50), (26, 56)], True, 'a3', 'a1')] + [dot(32, 32, 3.6, 'line')]


def plane_auto():
    return plane_sheet(32, 38, 20) + badge('pointer', 'tr', 'line', 30)


def axis():
    return [line(32, 4, 32, 60, 'a3'), arrow_head(32, 4, -90, 7)]


def axis_edge():
    return block(-12, -12, 0, 12, 12, 16, 1.0, 30, 40) + [line(*iso(12, -12, -14, 1, 30, 40), *iso(12, -12, 32, 1, 30, 40), 'a3')]


def axis_normal_to_face():
    return block(-14, -14, 0, 14, 14, 8, 1.0, 32, 46) + [line(32, 38, 32, 4, 'a3'), arrow_head(32, 4, -90, 7), dot(32, 38, 3.4, 'line')]


def axis_through_cylinder():
    return cylinder_shape(32, 20, 46, 16, 7) + [line(32, 4, 32, 60, 'a3')]


def axis_two_planes():
    return [poly([(4, 30), (36, 18), (60, 34), (28, 46)], True, 'line', 'p1'), poly([(32, 8), (32, 56)], stroke='a3'), poly([(20, 14), (44, 22), (44, 50), (20, 42)], True, 'line', 'p2'),
            line(32, 10, 32, 58, 'a3')]


def axis_two_points():
    return [line(14, 56, 50, 8, 'a3'), dot(20, 48, 4, 'line'), dot(44, 16, 4, 'line')]


def point_vertex():
    return block(-14, -14, 0, 14, 14, 14, 1.0, 32, 39) + [ring(*iso(14, -14, 14, 1, 32, 39), 5, 'a3', 3.6)]


def point_center():
    return [circle(32, 32, 22, 'line'), ring(32, 32, 5, 'a3', 3.6)]


def point_edge_plane():
    return plane_sheet(32, 42, 20, 'line', 'p1') + [line(46, 6, 22, 58, 'line'), ring(31.6, 37.5, 5, 'a3', 3.6)]


def point_three_planes():
    return [poly([(6, 40), (32, 28), (58, 40), (32, 52)], True, 'line', 'p1'), poly([(32, 6), (32, 52)], stroke='line'), poly([(32, 28), (32, 6)], stroke='line'),
            poly([(10, 18), (32, 28), (32, 52), (10, 42)], True, 'line', 'p2'), ring(32, 28, 5, 'a3', 3.6)]


def point_two_edges():
    return [line(6, 52, 58, 20, 'line'), line(14, 12, 46, 60, 'line'), ring(34.3, 34.6, 5, 'a3', 3.6)]


def point_along_path():
    return [P('M4 50C18 50 26 22 40 22C50 22 54 30 60 34', 'line'), ring(26, 33, 5, 'a3', 3.6)]


def origin():
    return [line(32, 34, 32, 6, 'a3'), arrow_head(32, 6, -90, 6), line(32, 34, 56, 48, 'line'), arrow_head(56, 48, 30, 6, 'line'), line(32, 34, 8, 48, 'guide'),
            arrow_head(8, 48, 150, 6, 'guide'), C(32, 34, 5, 'line', 'gap', 3)]


def joint_origin():
    return [line(32, 34, 32, 8, 'a3'), line(32, 34, 54, 46, 'a3'), line(32, 34, 10, 46, 'a3'), C(32, 34, 8, 'line', 'gap', 3.4), dot(32, 34, 3)]


# ---- solids and features --------------------------------------------------------------------

def box():
    return block(-14, -14, 0, 14, 14, 22, 1.0, 32, 42, 'a1', 'a2', 'a3', 'line')[:3] + block(-14, -14, 0, 14, 14, 22, 1.0, 32, 42)[3:]


def _active_block(x0, y0, z0, x1, y1, z1, k=1.0, ox=32.0, oy=32.0):
    return block(x0, y0, z0, x1, y1, z1, k, ox, oy, 'a1', 'a2', 'a2', 'a3')


def body():
    return block(-14, -14, 0, 14, 14, 20, 1.0, 32, 42)


def component():
    return block(-14, -14, 0, 14, 14, 20, 1.0, 32, 42)


def extrude():
    base = [poly([iso(-16, -16, 0, 1, 32, 48), iso(16, -16, 0, 1, 32, 48), iso(16, 16, 0, 1, 32, 48), iso(-16, 16, 0, 1, 32, 48)], True, 'line', 'p1')]
    return base + _active_block(-10, -10, 0, 10, 10, 20, 1.0, 32, 48) + arrow(52, 30, 52, 8, 'a3', 6)


def extrude_cut():
    """A block with a rectangular pocket and the cut direction pointing into it."""
    pocket = [iso_poly([(-8, -8, 12), (8, -8, 12), (8, 8, 12), (-8, 8, 12)], 1.0, 32, 42, close=True, stroke='a3', fill='gap'),
              iso_poly([(-8, 8, 12), (-8, -8, 12), (8, -8, 12)], 1.0, 32, 42, stroke='a3')]
    return block(-16, -16, 0, 16, 16, 12, 1.0, 32, 42) + pocket + arrow(32, 2, 32, 24, 'a3', 6)


def revolve():
    return [line(12, 4, 12, 60, 'guide', 2.6), P('M12 16L28 16L28 28L40 28L40 48L12 48', 'line', 'p1'), ellipse(26, 48, 26, 8, 'a3'),
            P('M48 22A22 8 0 0 1 52 32', 'a3'), arrow_head(52, 32, 80, 6)]


def sweep():
    return [P('M10 54C10 32 24 20 52 20', 'guide', width=2.8), circle(10, 48, 8, 'a3', 'a1'), P('M18 48C18 34 30 28 52 28L52 12C24 12 2 26 2 48', 'a3')]


def loft():
    return [ellipse(20, 50, 14, 6, 'line', 'p1'), poly([(34, 8), (58, 8), (58, 22), (34, 22)], True, 'line', 'p1'), P('M6 50C10 30 30 20 34 22', 'a3'), P('M34 50C40 34 52 28 58 22', 'a3')]


def fillet():
    return [P('M8 56L8 32A20 20 0 0 1 28 12L56 12L56 56Z', 'line', 'p1'), P('M8 32A20 20 0 0 1 28 12', 'a3', width=6)]


def chamfer():
    return [poly([(8, 56), (8, 30), (26, 12), (56, 12), (56, 56)], True, 'line', 'p1'), line(8, 30, 26, 12, 'a3', 6)]


def shell():
    return block(-16, -16, 0, 16, 16, 18, 1.0, 32, 42) + [iso_poly([(-10, -10, 18), (10, -10, 18), (10, 10, 18), (-10, 10, 18)], 1, 32, 42, close=True, stroke='a3', fill='gap')] + \
        [iso_poly([(-10, 10, 18), (-10, -10, 18), (10, -10, 18)], 1, 32, 42, stroke='a3')]


def hole():
    return block(-16, -16, 0, 16, 16, 12, 1.0, 32, 40) + [ellipse(32, 30, 10, 5.5, 'a3', 'gap'), line(32, 4, 32, 22, 'a3'), arrow_head(32, 22, 90, 6)]


def thread():
    out = [poly([(20, 8), (44, 8), (44, 56), (20, 56)], True, 'line', 'p1')]
    for y in range(14, 54, 8):
        out.append(line(16, y + 4, 48, y, 'a3', 3.6))
    return out


def draft():
    return [poly([(14, 54), (22, 12), (50, 12), (50, 54)], True, 'line', 'p1'), line(14, 54, 22, 12, 'a3', 5.6)] + dashed(14, 54, 14, 10, 4, 3, 'guide', 2.6) + [arc(14, 54, 30, -90, -79, 'guide', 2.6)]


def rib():
    return [poly([(6, 54), (6, 16), (16, 16), (16, 44), (58, 44), (58, 54)], True, 'line', 'p1'), poly([(16, 20), (52, 44), (16, 44)], True, 'a3', 'a1')]


def web():
    return [poly([(4, 56), (4, 8), (12, 8), (12, 48), (60, 48), (60, 56)], True, 'line', 'p1')] + [poly([(12, 16 + i * 0), (40, 48)], stroke='a3') for i in range(1)] + \
        [line(12, 30, 26, 48, 'a3'), line(12, 16, 40, 48, 'a3')]


def boss():
    return block(-18, -18, 0, 18, 18, 8, 1.0, 32, 46) + cylinder_shape(32, 20, 34, 9, 4.5, 'a1', 'a3', 'a1')


def emboss():
    return block(-18, -18, 0, 18, 18, 10, 1.0, 32, 40) + [P('M22 30L28 20L34 30L40 22', 'a3', width=4.8)]


def presspull():
    return block(-16, -16, 0, 16, 16, 12, 1.0, 32, 46) + arrow(32, 30, 32, 6, 'a3', 6)


def thicken():
    return [P('M6 40C22 28 42 28 58 40', 'line'), P('M6 52C22 40 42 40 58 52', 'a3'), P('M6 40L6 52M58 40L58 52', 'a3')] + arrow(32, 31, 32, 16, 'guide', 5, 2.6)


def offset_face():
    return block(-14, -14, 0, 14, 14, 10, 1.0, 30, 46) + [iso_poly([(-14, -14, 24), (14, -14, 24), (14, 14, 24), (-14, 14, 24)], 1, 30, 46, close=True, stroke='a3', fill='a1')] + \
        arrow(52, 34, 52, 16, 'guide', 5, 2.6)


def offset_surface():
    return [P('M6 50C20 36 44 36 58 50', 'line'), P('M6 34C20 20 44 20 58 34', 'a3')] + arrow(32, 38, 32, 26, 'guide', 5, 2.6)


def offset_symmetric():
    return [P('M6 32C20 22 44 22 58 32', 'line'), P('M6 20C20 10 44 10 58 20', 'a3'), P('M6 44C20 34 44 34 58 44', 'a3')]


def offset_two_sides():
    return [P('M6 32C20 22 44 22 58 32', 'line'), P('M6 16C20 6 44 6 58 16', 'a3'), P('M6 50C20 40 44 40 58 50', 'a3', width=3)]


def delete_face():
    return block(-14, -14, 0, 14, 14, 18, 1.0, 30, 42) + badge('x', 'br', 'a3', 30)


def replace_face():
    return block(-14, -14, 0, 14, 14, 14, 1.0, 30, 44) + [P('M10 20C20 8 40 8 50 14', 'a3')] + badge('replace', 'br', 'a3', 28)


def cut():
    return block(-16, -16, 0, 16, 16, 18, 1.0, 32, 44) + [poly([iso(-6, -16, 18, 1, 32, 44), iso(-6, 4, 18, 1, 32, 44), iso(16, 4, 18, 1, 32, 44)], stroke='a3'),
                                                            iso_poly([(-6, 4, 18), (-6, 4, 6), (16, 4, 6)], 1, 32, 44, stroke='a3')]


def split_body():
    return block(-14, -14, 0, 14, 14, 18, 1.0, 32, 43) + [poly([(4, 31), (36, 15), (60, 31), (28, 47)], True, 'a3', 'a1')]


def split_face():
    return [poly([(6, 22), (34, 8), (58, 22), (30, 36)], True, 'line', 'p1'), P('M20 15C26 22 34 22 44 15', 'a3')]


def mirror():
    return dashed(32, 4, 32, 60, 5, 4, 'guide') + block(-8, -8, 0, 8, 8, 14, 0.9, 16, 40) + _active_block(-8, -8, 0, 8, 8, 14, 0.9, 48, 40)


def pattern_rect():
    out = []
    for i, (x, y) in enumerate(((16, 18), (40, 18), (16, 42), (40, 42))):
        out.append(rrect(x - 8, y - 8, 16, 16, 3, 'a3' if i else 'line', 'a1' if i else 'p1'))
    return out


def pattern_circ():
    out = [circle(32, 32, 18, 'guide', width=2.6)]
    for i in range(6):
        a = math.radians(-90 + 60 * i)
        out.append(circle(32 + 18 * math.cos(a), 32 + 18 * math.sin(a), 6.5, 'a3' if i else 'line', 'a1' if i else 'p1'))
    return out


def pattern_path():
    out = [P('M6 52C18 52 22 20 34 20C44 20 48 38 58 38', 'guide', width=2.6)]
    for i, (x, y) in enumerate(((8, 52), (22, 34), (38, 21), (54, 35))):
        out.append(rrect(x - 6, y - 6, 12, 12, 2.5, 'a3' if i else 'line', 'a1' if i else 'p1'))
    return out


def pattern():
    out = []
    for i, (x, y) in enumerate(((18, 20), (46, 20), (18, 46), (46, 46))):
        out.append(circle(x, y, 9, 'a3' if i else 'line', 'a1' if i else 'p1'))
    return out


def pattern_center():
    return [circle(32, 32, 20, 'guide', width=2.6), C(32, 32, 7, 'a3', 'a1'), dot(32, 12, 3.4, 'line'), dot(52, 32, 3.4, 'line'), dot(32, 52, 3.4, 'line'), dot(12, 32, 3.4, 'line')]


def pattern_flip():
    return arrow(32, 32, 58, 32, 'line', 6) + arrow(32, 32, 6, 32, 'a3', 6) + [dot(32, 32, 4, 'line')]


def cylinder():
    return cylinder_shape(32, 18, 48, 18, 7, 'a1', 'a3', 'a2')


def cone():
    return [P('M14 46L32 10L50 46A18 7 0 0 1 14 46Z', 'a3', 'a1'), P('M14 46A18 7 0 0 0 50 46', 'a3')]


def sphere():
    return [circle(32, 32, 22, 'a3', 'a1'), ellipse(32, 32, 22, 8, 'a3', None, 2.6)]


def torus():
    return [ellipse(32, 34, 26, 15, 'a3', 'a1'), ellipse(32, 32, 10, 4.5, 'a3', 'gap'), P('M18 30A14 5 0 0 0 46 30', 'a3', width=2.6)]


def coil():
    d = 'M14 54'
    y = 54
    for i in range(4):
        d += 'C14 %s 50 %s 50 %s' % (n(y - 6), n(y - 4), n(y - 5))
        d += 'C50 %s 14 %s 14 %s' % (n(y - 6), n(y - 8), n(y - 10))
        y -= 10
    return [P(d, 'a3')]


def pipe():
    return [P('M6 54L6 32A20 20 0 0 1 26 12L58 12', 'a3'), P('M20 54L20 32A6 6 0 0 1 26 26L58 26', 'a3'), ellipse(13, 54, 7, 3, 'a3', 'a1')]


def dome():
    return block(-16, -16, 0, 16, 16, 8, 1.0, 32, 48) + [P('M18 38A15 15 0 0 1 46 38', 'a3', 'a1'), P('M18 38A14 6 0 0 0 46 38', 'a3', width=2.6)]


def bounding_solid():
    return [poly([(10, 18), (32, 8), (54, 18), (54, 44), (32, 56), (10, 44)], True, 'guide', None, 2.6)] + [circle(32, 32, 12, 'a3', 'a1')]


def spun():
    return [line(10, 6, 10, 58, 'guide', 2.6), P('M10 14C24 14 26 24 22 32C18 42 28 50 40 50L10 50', 'a3', 'a1'), P('M40 50A30 6 0 0 1 10 56', 'a3', width=2.6)]


def lip():
    return [poly([(6, 56), (6, 22), (58, 22), (58, 56)], stroke='line'), poly([(6, 22), (6, 12), (22, 12), (22, 22)], True, 'a3', 'a1'), poly([(42, 22), (42, 12), (58, 12), (58, 22)], True, 'a3', 'a1')]


def snap_fit():
    return [poly([(8, 56), (8, 20), (18, 20), (18, 56)], True, 'line', 'p1'), poly([(18, 30), (40, 30), (40, 18), (52, 34), (40, 40), (18, 40)], True, 'a3', 'a1')]


def gusset_shape(side):
    out = [poly([(6, 58), (6, 6), (14, 6), (14, 50), (58, 50), (58, 58)], True, 'line', 'p1')]
    out.append(poly([(14, 16), (48, 50), (14, 50)], True, 'a3', 'a1'))
    return out


def gusset():
    return gusset_shape(0)


# ---- welds: joints in section (plates passive, the weld in the accent) -------------------------
# Plates are 18 high (y 28..46); a butt joint's plates meet near x = 32.

def _plates(*polys):
    return [poly(p, True, 'line', 'p1', 3.2) for p in polys]


def _bead(points, crown=None):
    out = [poly(points, True, 'a3', 'a1', 3.4)]
    if crown:
        out.append(P(crown, 'a3', 'a1', 3.4))
    return out


def _groove(kind):
    L, R = 4, 60
    top, bot = 28, 46
    if kind == 'square':
        return _plates([(L, top), (29, top), (29, bot), (L, bot)], [(35, top), (R, top), (R, bot), (35, bot)]) + \
            _bead([(29, top), (35, top), (35, bot), (29, bot)], 'M27 28Q32 21 37 28Z')
    if kind == 'v':
        return _plates([(L, top), (23, top), (30, bot), (L, bot)], [(41, top), (R, top), (R, bot), (34, bot)]) + \
            _bead([(23, top), (41, top), (34, bot), (30, bot)], 'M21 28Q32 19 43 28Z')
    if kind == 'bevel':
        return _plates([(L, top), (29, top), (29, bot), (L, bot)], [(44, top), (R, top), (R, bot), (33, bot)]) + \
            _bead([(29, top), (44, top), (33, bot), (29, bot)], 'M27 28Q36 19 46 28Z')
    if kind == 'y':
        return _plates([(L, top), (23, top), (30, 39), (30, bot), (L, bot)], [(41, top), (R, top), (R, bot), (34, bot), (34, 39)]) + \
            _bead([(23, top), (41, top), (34, 39), (34, bot), (30, bot), (30, 39)], 'M21 28Q32 19 43 28Z')
    if kind == 'hy':
        return _plates([(L, top), (30, top), (30, bot), (L, bot)], [(44, top), (R, top), (R, bot), (34, bot), (34, 39)]) + \
            _bead([(30, top), (44, top), (34, 39), (34, bot), (30, bot)], 'M28 28Q37 19 46 28Z')
    if kind == 'u':
        return [P('M4 28L22 28Q24 38 30 40L30 46L4 46Z', 'line', 'p1', 3.2), P('M60 28L42 28Q40 38 34 40L34 46L60 46Z', 'line', 'p1', 3.2),
             P('M22 28L42 28Q40 38 34 40L34 46L30 46L30 40Q24 38 22 28Z', 'a3', 'a1', 3.4), P('M20 28Q32 19 44 28Z', 'a3', 'a1', 3.4)]
    if kind == 'j':
        return [poly([(L, top), (30, top), (30, bot), (L, bot)], True, 'line', 'p1', 3.2), P('M60 28L44 28Q42 38 34 40L34 46L60 46Z', 'line', 'p1', 3.2),
                P('M30 28L44 28Q42 38 34 40L34 46L30 46Z', 'a3', 'a1', 3.4), P('M28 28Q37 19 46 28Z', 'a3', 'a1', 3.4)]
    if kind == 'x':
        return _plates([(L, 24), (24, 24), (30, 37), (24, 50), (L, 50)], [(40, 24), (R, 24), (R, 50), (40, 50), (34, 37)]) + \
            _bead([(24, 24), (40, 24), (34, 37), (40, 50), (24, 50), (30, 37)])
    if kind == 'k':
        return _plates([(L, 24), (30, 24), (30, 50), (L, 50)], [(42, 24), (R, 24), (R, 50), (42, 50), (34, 37)]) + \
            _bead([(30, 24), (42, 24), (34, 37), (42, 50), (30, 50)])
    raise KeyError(kind)


def _tee(fillets=(True, True)):
    out = _plates([(4, 42), (60, 42), (60, 54), (4, 54)], [(26, 8), (38, 8), (38, 42), (26, 42)])
    if fillets[0]:
        out += _bead([(14, 42), (26, 42), (26, 30)])
    if fillets[1]:
        out += _bead([(38, 30), (38, 42), (50, 42)])
    return out


def _lap():
    return _plates([(4, 24), (42, 24), (42, 34), (4, 34)], [(22, 34), (60, 34), (60, 44), (22, 44)])


def weld_groove_square():
    return _groove('square')


def weld_groove_v():
    return _groove('v')


def weld_groove_bevel():
    return _groove('bevel')


def weld_groove_y():
    return _groove('y')


def weld_groove_hy():
    return _groove('hy')


def weld_groove_u():
    return _groove('u')


def weld_groove_j():
    return _groove('j')


def weld_groove_x():
    return _groove('x')


def weld_groove_k():
    return _groove('k')


def weld():
    return _tee()


def weld_type_fillet():
    return _tee()


def weld_type_groove():
    return _groove('v')


def weld_type_groove_fillet():
    return _plates([(4, 42), (60, 42), (60, 54), (4, 54)], [(26, 8), (38, 8), (38, 34), (26, 34)]) + \
        _bead([(14, 42), (26, 34), (38, 34), (50, 42)])


def weld_type_root_gap():
    return _plates([(4, 28), (26, 28), (26, 46), (4, 46)], [(38, 28), (60, 28), (60, 46), (38, 46)]) + [line(29, 52, 35, 52, 'guide', 2.6)] + \
        _bead([(26, 28), (38, 28), (38, 46), (26, 46)], 'M24 28Q32 21 40 28Z')


def weld_backing_run():
    return _groove('v') + _bead([(28, 46), (36, 46)], 'M28 46Q32 54 36 46Z')[1:]


def weld_type_edge():
    return _plates([(10, 20), (54, 20), (54, 30), (10, 30)], [(10, 34), (54, 34), (54, 44), (10, 44)]) + [P('M10 18Q2 32 10 46Z', 'a3', 'a1', 3.4)]


def weld_type_flanged_butt():
    return [P('M4 46L18 46Q26 46 26 38L26 24L30 24L30 50L4 50Z', 'line', 'p1', 3.2), P('M60 46L46 46Q38 46 38 38L38 24L34 24L34 50L60 50Z', 'line', 'p1', 3.2),
            P('M26 24Q32 14 38 24Z', 'a3', 'a1', 3.4)]


def weld_type_flanged_corner():
    return [P('M8 54L8 22L12 22L12 50L54 50L54 54Z', 'line', 'p1', 3.2), P('M16 18L16 46L44 46Q52 46 52 38', 'line', None, 3.2), P('M8 22Q12 12 18 18Z', 'a3', 'a1', 3.4)]


def weld_type_spot():
    return _lap() + [ellipse(32, 34, 8, 5, 'a3', 'a2', 3.2)]


def weld_type_fusion_spot():
    return [rrect(6, 10, 40, 30, 3, 'line', 'p1', 3.2), rrect(18, 24, 40, 30, 3, 'line', 'p2', 3.2), C(32, 32, 7, 'a3', 'a2', 3.2)]


def weld_type_fusion_seam():
    return [rrect(6, 10, 40, 30, 3, 'line', 'p1', 3.2), rrect(18, 24, 40, 30, 3, 'line', 'p2', 3.2), P('M20 32Q26 28 32 32Q38 36 44 32', 'a3', width=5.5)]


def weld_type_resistance_seam():
    return [rrect(4, 30, 56, 8, 2, 'line', 'p1', 3.2), circle(32, 16, 11, 'a3', 'a1'), circle(32, 52, 11, 'a3', 'a1'), dot(32, 16, 3, 'a3'), dot(32, 52, 3, 'a3')]


def weld_type_seam_only():
    return [rrect(8, 14, 48, 36, 4, 'line', 'p1', 3.2)] + dashed(14, 32, 52, 32, 5, 3.5, 'a3', 4.8)


def weld_type_plug_slot():
    return _lap() + [P('M26 24L26 34L34 34L34 24Z', 'a3', 'a2', 3.2), P('M24 24Q30 18 36 24Z', 'a3', 'a1', 3.2)]


def weld_type_stud():
    return _plates([(4, 44), (60, 44), (60, 54), (4, 54)]) + [poly([(26, 10), (38, 10), (38, 40), (26, 40)], True, 'line', 'p2', 3.2)] + _bead([(20, 44), (26, 38), (38, 38), (44, 44)])


def weld_type_projection():
    return _plates([(4, 22), (60, 22), (60, 32), (4, 32)], [(4, 40), (60, 40), (60, 50), (4, 50)]) + [P('M12 32Q18 42 24 32Z', 'a3', 'a1', 3.2), P('M40 32Q46 42 52 32Z', 'a3', 'a1', 3.2)]


def weld_type_overlay():
    return _plates([(4, 34), (60, 34), (60, 52), (4, 52)]) + [P('M4 34Q11 24 18 34Q25 24 32 34Q39 24 46 34Q53 24 60 34Z', 'a3', 'a1', 3.4)]


def weld_type_bead_line():
    return [line(6, 52, 58, 12, 'guide', 2.6), P('M10 49Q12 41 19 42Q21 34 28 35Q30 27 37 28Q39 20 46 21Q48 13 55 14', 'a3', width=5.2)]


def weld_type_friction():
    return cylinder_shape(20, 18, 44, 8, 4) + cylinder_shape(44, 18, 44, 8, 4, 'a1', 'a3', 'a1') + curved_arrow(44, 10, 9, 200, 340, 'a3', 5, 2.8)


def weld_type_friction_stir():
    return _plates([(4, 36), (31, 36), (31, 52), (4, 52)], [(33, 36), (60, 36), (60, 52), (33, 52)]) + \
        [poly([(24, 8), (40, 8), (40, 28), (24, 28)], True, 'a3', 'a1', 3.2), line(32, 28, 32, 42, 'a3', 4.6)]


def weld_type_stake():
    return _plates([(4, 24), (60, 24), (60, 34), (4, 34)], [(26, 34), (38, 34), (38, 58), (26, 58)]) + [line(32, 8, 32, 30, 'a3', 5), arrow_head(32, 30, 90, 7)]


def weld_type_sheet_rip():
    return [P('M10 56L10 16L48 16', 'line', None, 5), P('M18 8L56 8L56 48', 'line', None, 5), line(10, 16, 18, 8, 'a3', 5.5)]


def _lap_badge(name):
    return lambda: _lap() + badge(name, 'tr', 'a3', 30)


weld_type_cold_pressure = _lap_badge('arrows-down')
weld_type_diffusion = _lap_badge('temperature')
weld_type_explosion = _lap_badge('bomb')
weld_type_magnetic_pulse = _lap_badge('magnet')
weld_type_ultrasonic = _lap_badge('wave-sine')


def weld_new_bead():
    return _tee((True, False)) + badge('plus', 'tr', 'a3', 30)


def weld_define():
    return _tee() + badge('pencil', 'tr', 'a3', 30)


def weld_convert():
    return _tee() + badge('box', 'tr', 'a3', 30)


def weld_folder():
    return T('folder', fill=[0], fill_role='p1') + badge(lambda box: _tee_small(box), 'br', 'a3', 34)


def weld_folder_tack():
    return T('folder', fill=[0], fill_role='p1') + [dot(24, 40, 4), dot(34, 40, 4), dot(44, 40, 4)]


def _tee_small(box):
    x, y, s = box
    k = s / 64.0
    f = lambda px, py: (x + px * k, y + py * k)
    return [poly([f(4, 42), f(60, 42), f(60, 56), f(4, 56)], True, 'line', 'p1', 2.6), poly([f(24, 8), f(40, 8), f(40, 42), f(24, 42)], True, 'line', 'p1', 2.6),
            poly([f(8, 42), f(24, 42), f(24, 26)], True, 'a3', 'a1', 2.6)]


def weld_symbol():
    return [line(8, 54, 24, 34, 'line'), arrow_head(8, 54, 130, 7, 'line'), line(24, 34, 58, 34, 'line'), poly([(34, 34), (34, 48), (48, 34)], True, 'a3', 'a1')]


def weld_state_clash():
    return _tee((True, False)) + badge('alert-triangle', 'tr', 'a3', 30)


def weld_state_lost_reference():
    return _tee((True, False)) + badge('unlink', 'tr', 'a3', 30)


def weld_state_no_mass():
    return _tee((True, False)) + badge('scale', 'tr', 'a3', 30)


def weld_state_tight():
    return _tee((True, False)) + badge('arrows-minimize', 'tr', 'a3', 30)


# ---- weld options (flat: one colour) ------------------------------------------------------------

W = 4.4


def _tee_line():
    return [poly([(6, 48), (58, 48)], stroke='line', width=W), poly([(32, 8), (32, 48)], stroke='line', width=W)]


def weld_both_sides():
    return _tee_line() + [poly([(18, 48), (32, 34), (32, 48)], True, 'line', 'line', W), poly([(46, 48), (32, 34), (32, 48)], True, 'line', 'line', W)]


def weld_face_flat():
    return [poly([(8, 56), (8, 8)], stroke='line', width=W), poly([(8, 56), (56, 56)], stroke='line', width=W), poly([(8, 20), (44, 56), (8, 56)], True, 'line', None, W)]


def weld_face_convex():
    return weld_face_flat()[:2] + [P('M8 20Q34 30 44 56L8 56Z', 'line', None, W)]


def weld_face_concave():
    return weld_face_flat()[:2] + [P('M8 20Q18 46 44 56L8 56Z', 'line', None, W)]


def weld_face_blended():
    return weld_face_flat()[:2] + [P('M8 16Q12 22 12 28Q16 46 38 52Q44 54 50 56L8 56Z', 'line', None, W)]


def weld_tint_concave():
    return weld_face_flat()[:2] + [P('M8 20Q18 46 44 56L8 56Z', 'line', 'line', W)] + [P('M8 20L44 56', 'gap', None, 2.4)]


def weld_end_square():
    return [P('M4 22L48 22L48 42L4 42', 'line', None, W)] + [line(x, 24, x + 4, 40, 'line', 2.6) for x in (10, 18, 26, 34)]


def weld_end_rounded():
    return [P('M4 22L42 22A10 10 0 0 1 42 42L4 42', 'line', None, W)] + [line(x, 24, x + 4, 40, 'line', 2.6) for x in (10, 18, 26, 34)]


def weld_end_tapered():
    return [P('M4 22L36 22L58 32L36 42L4 42', 'line', None, W)] + [line(x, 24, x + 4, 40, 'line', 2.6) for x in (10, 18, 26, 34)]


def weld_extent_chain():
    out = [line(4, 32, 60, 32, 'line', 2.6)]
    for x in (6, 26, 46):
        out.append(rrect(x, 18, 12, 8, 2, 'line', 'line', 2.4))
        out.append(rrect(x, 38, 12, 8, 2, 'line', 'line', 2.4))
    return out


def weld_extent_staggered():
    out = [line(4, 32, 60, 32, 'line', 2.6)]
    for x in (6, 26, 46):
        out.append(rrect(x, 18, 12, 8, 2, 'line', 'line', 2.4))
    for x in (16, 36):
        out.append(rrect(x, 38, 12, 8, 2, 'line', 'line', 2.4))
    return out


def weld_corner_mitre():
    return [poly([(10, 58), (10, 10), (58, 10)], stroke='line', width=10), line(4, 4, 16, 16, 'gap', 3)]


def weld_corner_wrap():
    return [P('M10 58L10 26A16 16 0 0 1 26 10L58 10', 'line', None, 10)]


def weld_flag_all_around():
    return [line(6, 56, 24, 34, 'line', W), line(24, 34, 58, 34, 'line', W), circle(24, 34, 7, 'line', 'gap', W)]


def weld_flag_field():
    return [line(6, 56, 24, 40, 'line', W), line(24, 40, 58, 40, 'line', W), line(24, 40, 24, 8, 'line', W), poly([(24, 8), (44, 14), (24, 20)], True, 'line', 'line', W)]


def weld_flag_tack():
    return [line(6, 44, 58, 44, 'line', 2.6)] + [rrect(x, 26, 8, 10, 2, 'line', 'line', 2.6) for x in (8, 28, 48)]


def weld_flip_side():
    return [line(4, 32, 60, 32, 'line', W), poly([(26, 6), (26, 26)], stroke='line', width=W), poly([(19, 13), (26, 6), (33, 13)], stroke='line', width=W),
            poly([(38, 38), (38, 58)], stroke='line', width=W), poly([(31, 51), (38, 58), (45, 51)], stroke='line', width=W)]


def weld_show_passes():
    return [poly([(4, 30), (22, 30), (30, 50)], stroke='line', width=W), poly([(60, 30), (42, 30), (34, 50)], stroke='line', width=W),
            P('M30 50Q32 42 34 50', 'line', 'line', 2.6), P('M28 44Q32 36 36 44', 'line', None, 2.6), P('M25 37Q32 28 39 37', 'line', None, 2.6),
            P('M22 30Q32 20 42 30', 'line', None, 2.6)]


def weld_show_penetration():
    return [poly([(4, 24), (22, 24), (29, 42)], stroke='line', width=W), poly([(60, 24), (42, 24), (35, 42)], stroke='line', width=W),
            P('M22 24L42 24L35 42L29 42Z', 'line', 'line', 2.6), P('M28 42Q32 56 36 42Z', 'line', None, W)]


def weld_show_section():
    return [P('M6 46L32 34L58 46L32 58Z', 'line', None, W), P('M32 8L32 34', 'line', None, W), poly([(22, 36), (32, 26), (32, 36)], True, 'line', 'line', 2.6)]


def weld_tangent_chain():
    return [P('M6 50L20 50A14 14 0 0 0 34 36L34 30A14 14 0 0 1 48 16L58 16', 'line', None, W)] + [dot(20, 50, 4.4, 'line'), dot(34, 33, 4.4, 'line'), dot(48, 16, 4.4, 'line')]


# ---- display styles (flat) ---------------------------------------------------------------------

def _cube_pts(k=1.0):
    return [iso(-14, -14, 14, k, 32, 32), iso(14, -14, 14, k, 32, 32), iso(14, 14, 14, k, 32, 32), iso(-14, 14, 14, k, 32, 32),
            iso(-14, 14, -14, k, 32, 32), iso(14, 14, -14, k, 32, 32), iso(14, -14, -14, k, 32, 32)]


def _cube_outline(fill=None, width=W):
    a, b, c, d, e, f, g = _cube_pts()
    return [poly([a, b, g, f, e, d], True, 'line', fill, width)]


def style_shaded():
    a, b, c, d, e, f, g = _cube_pts()
    return _cube_outline('line') + [poly([d, c, b], stroke='gap', width=3), poly([c, f], stroke='gap', width=3)]


def style_wireframe():
    a, b, c, d, e, f, g = _cube_pts()
    back = iso(-14, -14, -14, 1, 32, 32)
    return _cube_outline() + [poly([d, c, b], stroke='line', width=2.8), poly([c, f], stroke='line', width=2.8),
                              poly([a, back], stroke='line', width=2.2), poly([back, e], stroke='line', width=2.2), poly([back, g], stroke='line', width=2.2)]


def style_hidden_edges():
    a, b, c, d, e, f, g = _cube_pts()
    back = iso(-14, -14, -14, 1, 32, 32)
    out = _cube_outline() + [poly([d, c, b], stroke='line', width=2.8), poly([c, f], stroke='line', width=2.8)]
    for p in (a, e, g):
        out += dashed(back[0], back[1], p[0], p[1], 3, 3, 'line', 2.2)
    return out


def style_translucent():
    a, b, c, d, e, f, g = _cube_pts()
    back = iso(-14, -14, -14, 1, 32, 32)
    return [poly([d, c, b, a], True, None, 'line')] + _cube_outline() + [poly([d, c, b], stroke='line', width=2.8), poly([c, f], stroke='line', width=2.8),
                                                                       poly([a, back], stroke='line', width=2.2), poly([back, e], stroke='line', width=2.2), poly([back, g], stroke='line', width=2.2)]


# ---- sheet metal ---------------------------------------------------------------------------------

def sheet():
    return [P('M6 44L6 30L30 18L58 32L58 36L30 22L10 32L10 46Z', 'line', 'p1', 3.4)] + block(-18, -18, 0, 18, 18, 3.5, 1, 32, 40, 'a1', 'a2', 'a2', 'a3')


def flange():
    return block(-18, -6, 0, 18, 14, 3, 1, 32, 42) + block(-18, -6, 3, 18, -3, 26, 1, 32, 42, 'a1', 'a2', 'a2', 'a3')


def fold():
    return block(-18, -2, 0, 18, 16, 3, 1, 32, 42) + block(-18, -2, 3, 18, 1, 22, 1, 32, 42, 'a1', 'a2', 'a2', 'a3')


def unfold():
    return block(-20, -6, 0, 20, 18, 3, 1, 32, 44) + [iso_poly([(-20, -6, 3), (20, -6, 3), (20, -26, 3), (-20, -26, 3)], 1, 32, 44, close=True, stroke='a3', fill='a1')]


def refold():
    return flange() + badge('refresh', 'tr', 'a3', 26)


def hem():
    return [P('M6 22L46 22A10 10 0 0 1 46 42L16 42', 'a3', None, 5.6)]


def path_flange():
    return [P('M6 52L6 22A10 10 0 0 1 16 12L56 12', 'line', None, 4.6), P('M16 52L16 26A4 4 0 0 1 20 22L56 22', 'a3', None, 4.6), line(6, 52, 16, 52, 'a3', 4.6)]


def perforate():
    out = block(-20, -20, 0, 20, 20, 3, 1, 32, 38)
    for x, y in ((-10, -10), (2, -10), (14, -10), (-10, 2), (2, 2), (14, 2), (-10, 14), (2, 14)):
        cx, cy = iso(x - 2, y - 2, 3, 1, 32, 38)
        out.append(ellipse(cx, cy, 3.2, 1.9, 'a3', 'gap', 2.4))
    return out


def sheet_tab():
    return block(-20, -10, 0, 20, 16, 3, 1, 32, 42) + [iso_poly([(-8, -10, 3), (-8, -24, 3), (8, -24, 3), (8, -10, 3)], 1, 32, 42, close=True, stroke='a3', fill='a1')]


def convert_sheet():
    return block(-12, -12, 0, 12, 12, 16, 0.8, 18, 28) + arrow(30, 32, 40, 38, 'guide', 5, 2.6) + block(-12, -12, 0, 12, 12, 3, 0.9, 46, 46, 'a1', 'a2', 'a2', 'a3')


def dogbone():
    return [P('M8 8L56 8L56 24L28 24L28 56L8 56Z', 'line', 'p1', 4.2), circle(28, 24, 6, 'a3', 'gap', 3.6)]


# ---- frames (structural members) ------------------------------------------------------------------


def frame_member():
    return block(-22, -5, -5, 22, 5, 5, 1, 32, 32, 'a1', 'a2', 'a2', 'a3')


def rotate_member():
    return frame_member() + [P('M10 14A26 26 0 0 1 30 6', 'a3', None, 3.4), arrow_head(30, 6, 0, 6)]


def frame_cope():
    return block(-22, -5, -5, 22, 5, 5, 1, 32, 44) + block(-5, -5, 5, 5, 5, 24, 1, 32, 44, 'a1', 'a2', 'a2', 'a3')


def frame_plate():
    out = block(-18, -18, 0, 18, 18, 3, 1, 32, 38, 'a1', 'a2', 'a2', 'a3')
    for x, y in ((-12, -12), (10, -12), (-12, 10), (10, 10)):
        cx, cy = iso(x, y, 3, 1, 32, 38)
        out.append(ellipse(cx, cy, 3.2, 1.9, 'a3', 'gap', 2.4))
    return out


def end_cap():
    return block(-20, -5, -5, 12, 5, 5, 1, 30, 34) + block(12, -6, -6, 15, 6, 6, 1, 30, 34, 'a1', 'a2', 'a2', 'a3')


def end_cap_inward():
    return block(-20, -5, -5, 14, 5, 5, 1, 30, 34) + block(10, -5, -5, 14, 5, 5, 1, 30, 34, 'a1', 'a2', 'a2', 'a3')


def end_cap_outward():
    return block(-20, -5, -5, 10, 5, 5, 1, 30, 34) + block(10, -5, -5, 14, 5, 5, 1, 30, 34, 'a1', 'a2', 'a2', 'a3')


def _gusset_side(kind):
    """A gusset in a corner; the dot on the short rule says which side of the joint plane its thickness goes."""
    mark = {'center': 40, 'positive': 46, 'negative': 34}[kind]
    return [poly([(6, 58), (6, 6), (14, 6), (14, 50), (58, 50), (58, 58)], True, 'line', 'p1', 3.4), poly([(14, 16), (48, 50), (14, 50)], True, 'a3', 'a1', 3.4),
            P('M34 14L46 14', 'guide', None, 2.6), dot(mark, 14, 3.4, 'a3')]


def gusset_side_center():
    return _gusset_side('center')


def gusset_side_positive():
    return _gusset_side('positive')


def gusset_side_negative():
    return _gusset_side('negative')


# ---- surfaces and curves on surfaces ---------------------------------------------------------------

def _patch(fill='p1', st='line', w=None):
    return P('M6 40C16 30 22 26 32 30C42 34 48 30 58 22L58 42C48 50 42 54 32 50C22 46 16 50 6 58Z', st, fill, w)


def patch():
    return [P('M6 40C16 30 22 26 32 30C42 34 48 30 58 22', 'line'), P('M58 22L58 42', 'line'), P('M58 42C48 50 42 54 32 50C22 46 16 50 6 58', 'line'), P('M6 58L6 40', 'line'),
            P('M6 40C16 30 22 26 32 30C42 34 48 30 58 22L58 42C48 50 42 54 32 50C22 46 16 50 6 58Z', None, 'a1')][::-1]


def boundary():
    return [P('M6 40C16 30 22 26 32 30C42 34 48 30 58 22L58 42C48 50 42 54 32 50C22 46 16 50 6 58Z', None, 'a1'),
            P('M6 40C16 30 22 26 32 30C42 34 48 30 58 22', 'a3'), P('M58 42C48 50 42 54 32 50C22 46 16 50 6 58', 'a3'), P('M58 22L58 42', 'line'), P('M6 58L6 40', 'line')]


def boundary_fill():
    return [poly([(8, 12), (56, 12), (56, 52), (8, 52)], True, 'line', None), P('M8 30C20 24 28 40 56 30L56 52L8 52Z', 'a3', 'a1')]


def blend_surface():
    return [P('M4 52L20 52', 'line', None, 6), P('M44 12L60 12', 'line', None, 6), P('M20 52C34 52 30 12 44 12', 'a3', None, 4.6)]


def ruled():
    return [P('M6 18C20 8 40 8 58 18', 'line'), P('M6 50C20 58 40 58 58 46', 'line')] + [line(x, y0, x2, y1, 'a3', 2.6) for x, y0, x2, y1 in
                                                                                     ((10, 16, 10, 52), (22, 11.5, 22, 55.5), (34, 10.5, 34, 56), (46, 12.5, 46, 53.5), (56, 17, 56, 47))]


def stitch():
    return [P('M6 30L30 18L30 46L6 58Z', 'line', 'p1', 3.6), P('M34 18L58 6L58 34L34 46Z', 'line', 'p1', 3.6)] + \
        [line(26, 24, 38, 18, 'a3', 3.6), line(26, 34, 38, 28, 'a3', 3.6), line(26, 44, 38, 38, 'a3', 3.6)]


def unstitch():
    return [P('M4 32L26 21L26 49L4 60Z', 'line', 'p1', 3.6), P('M38 15L60 4L60 32L38 43Z', 'line', 'p1', 3.6)] + dashed(26, 35, 38, 29, 3, 3, 'a3', 3)


def untrim():
    return [P('M8 12L56 12L56 52L8 52Z', 'line', 'a1'), P('M8 36C20 26 30 40 40 30L40 52', 'guide', None, 2.6)]


def project_surface():
    return [_patch('p1')] + [P('M20 8C28 14 36 4 44 10', 'line', None, 3.4), P('M20 38C28 44 36 34 44 40', 'a3', None, 4.6)] + dashed(20, 12, 20, 34, 3, 3, 'guide', 2.4) + dashed(44, 14, 44, 36, 3, 3, 'guide', 2.4)


def intersection_curve():
    return [P('M4 30L34 14L60 28L30 46Z', 'line', 'p1', 3.4), P('M20 6L44 18L44 58L20 46Z', 'line', 'p2', 3.4), line(20, 36.5, 44, 25.5, 'a3', 5)]


def iso_curve():
    return [_patch('p1')] + [P('M20 33C20 40 22 46 22 49', 'a3', None, 4.4), P('M6 49C18 42 30 44 40 44C48 44 52 40 58 32', 'a3', None, 2.6)]


def reverse_normal():
    return [P('M6 46C20 34 44 34 58 46', 'line')] + arrow(32, 37, 32, 10, 'guide', 6, 3) + arrow(32, 40, 32, 58, 'a3', 6)


# ---- analysis ---------------------------------------------------------------------------------------

def curvature_comb():
    return [P('M6 52C18 52 24 30 34 26C44 22 50 30 58 20', 'line')] + \
        [line(x, y, x + dx, y + dy, 'a3', 2.4) for x, y, dx, dy in ((12, 51.4, -1, -6), (18, 48, -3, -9), (24, 40, -6, -9), (30, 29, -4, -9), (36, 25.4, 0, -10), (44, 26, 2, -8), (52, 25, 3, -7))] + \
        [P('M11 45.4C14 39 18 34 21 31C26 24 26 20 26 20C30 15 36 15 36 15C40 15 46 18 46 18C50 18 55 17 55 18', 'a3', None, 2.4)]


def curvature_map():
    return [P('M6 40C18 26 46 26 58 40L58 54L6 54Z', 'line', 'p1'), P('M14 34C24 28 40 28 50 34', 'a3', None, 6), P('M20 46L44 46', 'a2', None, 6)]


def zebra():
    out = [P('M6 22C20 12 44 12 58 22L58 52C44 44 20 44 6 52Z', 'line', 'p1')]
    for k in range(3):
        y = 24 + k * 9
        out.append(P('M8 %sC22 %s 42 %s 56 %s' % (y, y - 8, y - 8, y), 'a3', None, 4))
    return out


def iso_analysis():
    return [P('M6 22C20 12 44 12 58 22L58 52C44 44 20 44 6 52Z', 'line', 'p1')] + [P('M%s 14C%s 26 %s 38 %s 48' % (x, x - 2, x + 2, x), 'a3', None, 2.6) for x in (18, 32, 46)] + \
        [P('M6 34C20 26 44 26 58 34', 'a3', None, 2.6)]


def draft_analysis():
    return [poly([(14, 54), (22, 12), (50, 12), (50, 54)], True, 'line', 'p1'), poly([(14, 54), (22, 12), (30, 12), (24, 54)], True, None, 'a1'), line(14, 54, 22, 12, 'a3', 5)] + \
        arrow(58, 50, 58, 8, 'guide', 5, 2.6)


def edge_continuity():
    return [P('M4 48C14 48 22 44 30 32', 'line', None, 4.6), P('M30 32C38 20 46 16 60 16', 'a3', None, 4.6), C(30, 32, 6, 'a3', 'gap', 3)]


def min_radius():
    return [P('M6 52C16 52 22 26 34 22C46 18 52 30 58 34', 'line'), circle(32, 34, 12, 'a3', None, 2.8), line(32, 34, 32, 22, 'a3', 2.6), dot(32, 34, 2.8, 'a3')]


def silhouette():
    return [circle(32, 32, 20, None, 'p1'), ellipse(32, 32, 20, 7, 'line', None, 2.4)] + [circle(32, 32, 20, 'a3', None, 5)] + arrow(60, 6, 44, 20, 'guide', 5, 2.6)


def center_of_mass():
    return [circle(32, 32, 18, 'line'), P('M32 14A18 18 0 0 1 50 32L32 32Z', None, 'a3'), P('M32 50A18 18 0 0 1 14 32L32 32Z', None, 'a3'),
            line(32, 4, 32, 14, 'line', 3), line(32, 50, 32, 60, 'line', 3), line(4, 32, 14, 32, 'line', 3), line(50, 32, 60, 32, 'line', 3)]


# ---- assembly ------------------------------------------------------------------------------------

def joint():
    return block(-12, -8, 0, 12, 8, 10, 0.9, 18, 46) + block(-12, -8, 0, 12, 8, 10, 0.9, 46, 22) + [C(32, 34, 7, 'a3', 'gap', 3.6), dot(32, 34, 3)]


def as_built():
    return joint() + badge('check', 'br', 'a3', 28)


def _pair(rel):
    return block(-14, -10, 0, 14, 10, 8, 0.9, 32, 50) + block(-10, -8, 0, 10, 8, 8, 0.9, 32, 24, 'a1', 'a2', 'a2', 'a3') + rel


def constraint_mate():
    return _pair([])


def constraint_flush():
    return block(-10, -10, 0, 10, 10, 12, 0.9, 20, 40) + block(-8, -8, 0, 8, 8, 12, 0.9, 46, 40, 'a1', 'a2', 'a2', 'a3') + [line(4, 20, 60, 20, 'guide', 2.6)]


def constraint_angle():
    return [line(8, 54, 58, 54, 'line', 6), line(8, 54, 40, 12, 'a3', 6), arc(8, 54, 24, -53, 0, 'guide', 2.8)]


def constraint_distance():
    return block(-12, -10, 0, 12, 10, 8, 0.9, 32, 52) + block(-12, -10, 0, 12, 10, 8, 0.9, 32, 18, 'a1', 'a2', 'a2', 'a3') + [line(58, 20, 58, 44, 'a3', 2.8), arrow_head(58, 20, -90, 5), arrow_head(58, 44, 90, 5)]


def constraint_concentric():
    return [ellipse(32, 46, 22, 9, 'line', 'p1'), ellipse(32, 46, 9, 4, 'line', 'gap'), ellipse(32, 22, 14, 6, 'a3', 'a1'), line(32, 4, 32, 60, 'guide', 2.4)]


def constraint_insert():
    return [ellipse(32, 48, 22, 9, 'line', 'p1'), ellipse(32, 48, 9, 4, 'line', 'gap')] + cylinder_shape(32, 10, 36, 8, 3.5, 'a1', 'a3', 'a1') + [arrow_head(32, 44, 90, 6)]


def constraint_point_on_axis():
    return [line(32, 4, 32, 60, 'line'), dot(32, 26, 5), C(32, 26, 9, 'a3', None, 2.6)]


def constraint_tangent():
    return [line(4, 52, 60, 52, 'line', 6), circle(32, 32, 18, 'a3', 'a1'), dot(32, 50, 3.4, 'line')]


def cam():
    return [P('M32 10C46 10 54 24 50 38C46 52 36 56 28 54C16 50 12 38 16 26C20 14 26 10 32 10Z', 'a3', 'a1'), circle(30, 34, 5, 'line', 'gap', 3), poly([(24, 4), (40, 4)], stroke='line')]


def rack_pinion():
    out = [circle(32, 22, 14, 'a3', 'a1')]
    for i in range(8):
        a = math.radians(i * 45)
        out.append(line(32 + 14 * math.cos(a), 22 + 14 * math.sin(a), 32 + 19 * math.cos(a), 22 + 19 * math.sin(a), 'a3', 4))
    out.append(poly([(4, 44), (60, 44), (60, 56), (4, 56)], True, 'line', 'p1'))
    out += [line(x, 40, x, 44, 'line', 4) for x in (10, 20, 30, 40, 50)]
    return out


def screw():
    out = [poly([(26, 6), (38, 6), (38, 58), (26, 58)], True, 'line', 'p1')]
    out += [line(22, y + 5, 42, y, 'a3', 3.4) for y in range(10, 56, 7)]
    return out


def shaft_spline():
    out = [circle(32, 32, 22, 'line', 'p1'), circle(32, 32, 10, 'line', 'gap')]
    for i in range(8):
        a = math.radians(i * 45 + 22.5)
        out.append(line(32 + 10 * math.cos(a), 32 + 10 * math.sin(a), 32 + 16 * math.cos(a), 32 + 16 * math.sin(a), 'a3', 4.4))
    return out


def insert_mesh():
    """A box of triangles: an imported mesh."""
    a, b, c = iso(-14, -14, 14, 1, 32, 34), iso(14, -14, 14, 1, 32, 34), iso(14, 14, 14, 1, 32, 34)
    d, e, f = iso(-14, 14, 14, 1, 32, 34), iso(-14, 14, -14, 1, 32, 34), iso(14, 14, -14, 1, 32, 34)
    g = iso(14, -14, -14, 1, 32, 34)
    return [poly([a, b, c, d], True, None, 'a1'), poly([d, c, f, e], True, None, 'a2'), poly([c, b, g, f], True, None, 'a2'),
            poly([a, b, g, f, e, d], True, 'a3'), poly([d, c, b], stroke='a3', width=3), poly([c, f], stroke='a3', width=3),
            poly([a, c], stroke='a3', width=2.4), poly([d, f], stroke='a3', width=2.4), poly([c, g], stroke='a3', width=2.4)]


def press_in_hardware():
    """A press-in nut seated in a sheet."""
    return block(-20, -20, 0, 20, 20, 3, 1, 32, 44) + cylinder_shape(32, 26, 40, 10, 5, 'a1', 'a3', 'a2') + [ellipse(32, 26, 4.5, 2.2, 'a3', 'gap', 2.4)] + \
        arrow(32, 4, 32, 16, 'a3', 6)


# ---- drag scope: what a drag on a part moves -----------------------------------------------------
# Three parts stacked on each other; the ones a drag moves are solid (flat) or in the accent (model).

def _drag_flat(moving):
    boxes = [(6, 46, 52, 12), (12, 28, 32, 12), (12, 10, 18, 12)]
    out = [rrect(x, y, w, h, 2.5, 'line', 'line' if i in moving else None, 4) for i, (x, y, w, h) in enumerate(boxes)]
    return out + arrow(38, 16, 58, 16, 'line', 8, 4.4)


def drag_assembly():
    return _drag_flat((0, 1, 2))


def drag_subassembly():
    return _drag_flat((1, 2))


def drag_joint():
    return _drag_flat((2,))


def _selection_box(role, width):
    """A dashed selection rectangle being drawn, with the pointer at its corner."""
    return dashed(8, 8, 50, 8, 7, 6.5, role, width) + dashed(8, 8, 8, 50, 7, 6.5, role, width) + dashed(50, 8, 50, 27, 7, 6.5, role, width) + \
        dashed(8, 50, 27, 50, 7, 6.5, role, width) + [poly([(32, 32), (58, 41), (46, 46), (41, 58)], True, role, role, 3.4)]


def drag_none():
    return _selection_box('line', 4.4)


def _drag_model(moving, k=1.0, oy=44.0):
    out = []
    for i, (h, z0, z1) in enumerate([(15, 0, 7), (10, 7, 18), (6, 18, 30)]):
        paint = ('a1', 'a2', 'a2', 'a3') if i in moving else ('p1', 'p2', 'p3', 'line')
        out += block(-h, -h, z0, h, h, z1, k, 32, oy, *paint, width=3.2)
    return out + (arrow(47, 14, 60, 14, 'a3', 6.5, 3.8) if moving else [])


def drag_scope_assembly():
    return _drag_model((0, 1, 2))


def drag_scope_subassembly():
    return _drag_model((1, 2))


def drag_scope_joint():
    return _drag_model((2,))


def drag_scope_none():
    out = _drag_model((), 0.72, 41)
    for x0, y0, x1, y1 in ((6, 8, 58, 8), (58, 8, 58, 58), (58, 58, 6, 58), (6, 58, 6, 8)):
        out += dashed(x0, y0, x1, y1, 7, 7.5 if y0 == y1 else 7.33, 'a3', 3.8)
    return out


# ---- drawing lines and the review list -----------------------------------------------------------

def line_width_paper():
    """Lines on a sheet, each at its own width."""
    return T('file') + [line(23, 34, 41, 34, 'line', 3), line(23, 46, 41, 46, 'line', 8)]


def line_width_ideal():
    """Lines on the screen, all at one width whatever the zoom."""
    return T('device-desktop') + [line(20, 20, 44, 20, 'line', 3.4), line(20, 30, 44, 30, 'line', 3.4)]


# ---- added for SolidCraft v0.69 ------------------------------------------------------------------

def drawing_centre_line():
    """Holes in a row in a plate, and the chain line through them."""
    out = [rrect(5, 14, 54, 36, 3, 'line', 'p1', 2.55)] + [circle(x, 32, 7, 'line', 'gap', 2.55) for x in (19, 45)]
    return out + [P('M2 32L25 32M30.5 32L33.5 32M39 32L62 32', 'a3', None, 3)]


def end_plate():
    """A member's end closed by a bolted plate."""
    ox, oy = 24, 34
    out = block(-22, -6, -6, 9, 6, 6, 1, ox, oy) + block(9, -14, -14, 13, 14, 14, 1, ox, oy, 'a1', 'a1', 'a1', 'a3', 3.4)
    for y, z in ((-8, -8), (8, -8), (-8, 8), (8, 8)):
        cx, cy = iso(13, y, z, 1, ox, oy)
        out.append(dot(cx, cy, 2.8, 'a3'))
    return out


def extend_law():
    """A surface carried on past its edge at a set angle to itself; dashed, where it would run on straight."""
    f = lambda x, y, z: iso(x, y, z, 1, 30, 27)
    a, b, c, d = f(3, -14, 0), f(21, -14, 0), f(21, 14, 0), f(3, 14, 0)
    straight = dashed(*a, *b, 5, 5.4, 'guide', 2.8) + dashed(*b, *c, 5, 5.4, 'guide', 2.8) + dashed(*c, *d, 5, 5.4, 'guide', 2.8)
    return straight + [poly([f(-18, -14, 0), f(3, -14, 0), f(3, 14, 0), f(-18, 14, 0)], True, 'line', 'p1'),
                       poly([f(3, -14, 0), f(9, -14, -20), f(9, 14, -20), f(3, 14, 0)], True, 'a3', 'a1')]


def face_offset_curve():
    """A curve on a face at a set distance from the face's edge."""
    return [_patch('p1'), P('M6 58C16 50 22 46 32 50C42 54 48 50 58 42', 'line', None, 5.4), P('M6 48.5C16 40 22 36.5 32 40.5C42 44.5 48 40.5 58 32.5', 'a3', None, 4.4)]


def favorite_look():
    """A look from the palette, starred."""
    return T('palette', acc=(1, 2, 3)) + [C(46, 46, 17, stroke=None, fill='gap')] + T('star', acc=(0,), fill=[0], box=(30, 30, 33))


def helix():
    """A helix about its axis: strands in front solid, behind light."""
    back, front = [], []
    for i in range(3):
        y = 52 - 14 * i
        front.append(P('M14 %sC14 %s 50 %s 50 %s' % (n(y), n(y + 5), n(y - 2), n(y - 7)), 'a3', None, 4.8))
        if i < 2:
            back.append(P('M50 %sC50 %s 14 %s 14 %s' % (n(y - 7), n(y - 12), n(y - 9), n(y - 14)), 'guide', None, 2.8))
    return [P('M32 3L32 11M32 15.5L32 17M32 21.5L32 42.5M32 47L32 48.5M32 53L32 61', 'guide', None, 2.4)] + back + front + [dot(14, 52, 3.8), dot(50, 17, 3.8)]


def jog():
    """A panel stepped up by two bends and the short wall between them."""
    paint = ('a1', 'a2', 'a2', 'a3')
    return block(-18, -14, 15, 0, 14, 18, 1, 32, 42, *paint) + block(-3, -14, 0, 0, 14, 18, 1, 32, 42, *paint)[2:3] + \
        [iso_poly([(0, -14, 0), (0, 14, 0), (0, 14, 18), (0, -14, 18)], 1, 32, 42, close=True, stroke='a3', fill='a2')] + \
        block(0, -14, 0, 18, 14, 3, 1, 32, 42)


def joint_folder():
    """A folder and two links turning on one pin."""
    return T('folder', fill=[0], fill_role='p1') + [line(28, 49, 62, 49, 'gap', 17), C(45, 49, 14, None, 'gap'), line(29, 49, 37, 49, 'line', 9),
                                                    line(53, 49, 59, 49, 'line', 9), C(45, 49, 8, 'a3', 'gap', 4.6)]


def living_hinge():
    """A plate with rows of staggered slots."""
    ox, oy, s = 32, 32, 16
    out = block(-s, -s, 0, s, s, 3.5, 1, ox, oy)
    for row, spans in ((-8, ((-11, -2.5), (2.5, 11))), (0, ((-16, -8), (-3.5, 3.5), (8, 16))), (8, ((-11, -2.5), (2.5, 11)))):
        for a, b in spans:
            out.append(poly([iso(row, a, 3.5, 1, ox, oy), iso(row, b, 3.5, 1, ox, oy)], stroke='a3', width=3.6))
    return out


def midsurface():
    """A thin wall in section and the surface halfway through it."""
    return [P('M10 56L10 28A18 18 0 0 1 28 10L56 10L56 28L32 28A4 4 0 0 0 28 32L28 56Z', 'line', 'p1', 3.4), P('M19 62L19 30A11 11 0 0 1 30 19L62 19', 'a3', None, 5)]


def overhang_analysis():
    """A part on its build plate: the undersides that lean out too far."""
    return [line(6, 58, 58, 58, 'guide', 3), poly([(26, 56), (26, 36), (8, 20), (8, 8), (56, 8), (56, 20), (38, 36), (38, 56)], True, 'line', 'p1', 3.4),
            line(26, 36, 8, 20, 'a3', 6), line(38, 36, 56, 20, 'a3', 6)] + arrow(52, 54, 52, 36, 'guide', 6, 2.8)


def _quilt():
    """A sheet of 2 x 2 squares, seen straight on."""
    return [rrect(7, 7, 50, 50, 3, 'line', 'p1')]


def tspline():
    """A free-form sheet with a line that stops inside it, and its control points."""
    return [P('M6 24C18 8 30 26 58 12L58 44C32 58 18 40 6 56Z', 'line', 'p1', 3.6), P('M31 19.2C32 28 32 40 31 49.6', 'line', None, 2.8),
            P('M31 34.5C40 34.5 48 32 58 28', 'a3', None, 4), dot(31, 34.5, 4.4), ring(58, 28, 4), ring(31, 19.2, 4), ring(6, 24, 4)]


def tspline_split():
    """One square of the sheet cut into four."""
    return _quilt() + [poly([(32, 9.3), (54.7, 9.3), (54.7, 32), (32, 32)], True, None, 'a1'), line(32, 7, 32, 57, 'line', 3.4), line(7, 32, 57, 32, 'line', 3.4),
                       line(44.5, 7, 44.5, 32, 'a3', 4.4), line(32, 19.5, 57, 19.5, 'a3', 4.4)]


def tspline_merge():
    """Two squares of the sheet made one: the line between them goes."""
    return _quilt() + [line(32, 32, 32, 57, 'line', 3.4), poly([(7, 7), (57, 7), (57, 32), (7, 32)], True, 'a3', 'a1')] + dashed(32, 13.5, 32, 27, 3, 4.5, 'a3', 3) + \
        arrow(13, 19.5, 24, 19.5, 'a3', 6, 3.8) + arrow(51, 19.5, 40, 19.5, 'a3', 6, 3.8)


def wedge():
    """A box whose far side is lower: a ramp."""
    f = lambda x, y, z: iso(x, y, z, 1, 32, 42)
    top = [f(-14, -16, 22), f(14, -16, 22), f(14, -9, 22), f(-14, -9, 22)]
    slope = [f(-14, -9, 22), f(14, -9, 22), f(14, 17, 0), f(-14, 17, 0)]
    side = [f(14, -16, 0), f(14, -16, 22), f(14, -9, 22), f(14, 17, 0)]
    return [poly(q, True, None, r) for q, r in ((top, 'a1'), (slope, 'a2'), (side, 'a3'))] + [poly(q, True, 'line') for q in (top, slope, side)]

# ---- added for SolidCraft v0.78 ------------------------------------------------------------------

def drag_active():
    """Only the component being edited moves, its neighbours stay."""
    return _drag_flat((1,))


def drag_scope_active():
    return _drag_model((1,))


def _rounded_block(tangent):
    """A block with one rounded upright edge; `tangent(x)` draws the line where the round meets a flat."""
    r = [(14 * math.cos(math.radians(a)), 14 * math.sin(math.radians(a))) for a in range(0, 91, 10)]
    top = [iso(-14, -14, 14), iso(14, -14, 14)] + [iso(x, y, 14) for x, y in r] + [iso(-14, 14, 14)]
    foot = [iso(-14, 14, -14)] + [iso(x, y, -14) for x, y in reversed(r)] + [iso(14, -14, -14)]
    out = [poly([top[0], top[1]] + foot[::-1] + [top[-1]], True, 'line', None, W), poly(top[1:], stroke='line', width=3.2)]
    for x, y in ((14, 0), (0, 14)):
        (sx, y0), (_, y1) = iso(x, y, 14), iso(x, y, -14)
        out += tangent(sx, y0, y1)
    return out


def style_visible_tangents():
    """Lines where a round meets the flats, as strong as the other edges."""
    return _rounded_block(lambda x, y0, y1: [line(x, y0, x, y1, 'line', 3.2)])


def style_faint_tangents():
    return _rounded_block(lambda x, y0, y1: dashed(x, y0 + 4, x, y1 - 2, 2.6, 4, 'line', 1.9))


def style_sharp_edges():
    return _rounded_block(lambda x, y0, y1: [])


def tspline_split_lengthwise():
    """One square of the sheet cut in two along its length."""
    return _quilt() + [poly([(32, 9.3), (54.7, 9.3), (54.7, 32), (32, 32)], True, None, 'a1'), line(32, 7, 32, 57, 'line', 3.4), line(7, 32, 57, 32, 'line', 3.4),
                       line(44.5, 7, 44.5, 32, 'a3', 4.4)]


def tspline_split_crosswise():
    """One square of the sheet cut in two across."""
    return _quilt() + [poly([(32, 9.3), (54.7, 9.3), (54.7, 32), (32, 32)], True, None, 'a1'), line(32, 7, 32, 57, 'line', 3.4), line(7, 32, 57, 32, 'line', 3.4),
                       line(32, 19.5, 57, 19.5, 'a3', 4.4)]


# The corners of each side of a cube, z up, its front to the lower left as the view cube shows it.
_SIDES = {
    'top': ((-1, -1, 1), (1, -1, 1), (1, 1, 1), (-1, 1, 1)), 'bottom': ((-1, -1, -1), (1, -1, -1), (1, 1, -1), (-1, 1, -1)),
    'front': ((-1, 1, -1), (1, 1, -1), (1, 1, 1), (-1, 1, 1)), 'back': ((-1, -1, -1), (1, -1, -1), (1, -1, 1), (-1, -1, 1)),
    'right': ((1, -1, -1), (1, 1, -1), (1, 1, 1), (1, -1, 1)), 'left': ((-1, -1, -1), (-1, 1, -1), (-1, 1, 1), (-1, -1, 1)),
}


def _view_cube(side):
    """A cube with the side the camera looks at in the accent; one that faces away is seen through the cube."""
    s = 15.0
    quad = [iso(x * s, y * s, z * s) for x, y, z in _SIDES[side]]
    if side in ('top', 'front', 'right'):
        paint = {'top': 'p1', 'front': 'p2', 'right': 'p3'}
        paint[side] = 'a2'
        return block(-s, -s, -s, s, s, s, 1, 32, 32, paint['top'], paint['front'], paint['right'], 'line', 3.4) + [poly(quad, True, 'a3', None, 4)]
    a, b, g, f, e, d = (iso(x * s, y * s, z * s) for x, y, z in ((-1, -1, 1), (1, -1, 1), (1, -1, -1), (1, 1, -1), (-1, 1, -1), (-1, 1, 1)))
    c = iso(s, s, s)
    return [poly([a, b, g, f, e, d], True, None, 'p1'), poly(quad, True, 'a3', 'a2', 4), poly([a, b, g, f, e, d], True, 'line', None, 3.4),
            poly([d, c, b], stroke='line', width=2.4), poly([c, f], stroke='line', width=2.4)]


def view_top():
    return _view_cube('top')


def view_bottom():
    return _view_cube('bottom')


def view_front():
    return _view_cube('front')


def view_back():
    return _view_cube('back')


def view_left():
    return _view_cube('left')


def view_right():
    return _view_cube('right')


def view_iso():
    """The cube seen on its corner, that corner marked."""
    return block(-15, -15, -15, 15, 15, 15, 1, 32, 32, 'a1', 'a2', 'p2', 'line', 3.4) + [dot(32, 17 + 15, 5, 'a3')]


def weld_check():
    """The weld's section with a magnifier that ticks it off."""
    return weld() + badge('zoom-check', 'br', 'a3', 34.0)
