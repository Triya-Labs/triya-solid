# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
"""Original flat masters for the Weld panel's symbol pickers, on the 64 grid.

Each weld type and groove shows its elementary sign of ISO 2553 / AWS A2.4 standing on a reference
line; each finish shows the sign with its contour mark; each side shows the sign on that side of an
arrowed reference line. The signs are drawn from the standards' description of them (a V, a U on a
stem, two quarter rounds, ...), as the app's own weld symbols are. One colour, `line`; the sign is
heavy, the reference line light, so the sign carries at 16 px. MASTERS maps icon ids to drawings.
"""
import math
from functools import partial

from originals import arc, arrow_head, circle, dashed, dot, line, n, poly
from vocab import P

SIGN = 4.8  # the sign's stroke
REF = 2.8  # the reference line's stroke
CX = 32.0


def _ref(y):
    return [line(5, y, 59, y, 'line', REF)]


# ---- elementary signs -------------------------------------------------------------------------
# sign(base, h, d): the sign of height `h` whose foot stands on y = `base`, growing up (d = -1) or
# down (d = 1).

def _square(base, h, d):
    return [line(x, base, x, base + d * h, 'line', SIGN) for x in (CX - 8, CX + 8)]


def _v(base, h, d):
    w = 0.56 * h
    return [poly([(CX - w, base + d * h), (CX, base), (CX + w, base + d * h)], stroke='line', width=SIGN)]


def _bevel(base, h, d):
    x = CX - 0.36 * h
    return [poly([(x, base + d * h), (x, base), (x + 0.76 * h, base + d * h)], stroke='line', width=SIGN)]


def _y(base, h, d):
    w, root = 0.5 * h, base + d * 0.38 * h
    return [line(CX, base, CX, root, 'line', SIGN), poly([(CX - w, base + d * h), (CX, root), (CX + w, base + d * h)], stroke='line', width=SIGN)]


def _hy(base, h, d):
    x = CX - 0.34 * h
    return [line(x, base, x, base + d * h, 'line', SIGN), line(x, base + d * 0.38 * h, x + 0.72 * h, base + d * h, 'line', SIGN)]


def _u(base, h, d):
    r = 0.4 * h
    bottom, top = base + d * 0.3 * h, base + d * h
    turn = 0 if d < 0 else 1
    cup = 'M%s %sL%s %sA%s %s 0 0 %d %s %sL%s %s' % (
        n(CX - r), n(top), n(CX - r), n(bottom + d * r), n(r), n(r), turn, n(CX + r), n(bottom + d * r), n(CX + r), n(top))
    return [line(CX, base, CX, bottom, 'line', SIGN), P(cup, 'line', None, SIGN)]


def _j(base, h, d):
    r = 0.5 * h
    x, bottom, top = CX - 0.26 * h, base + d * 0.3 * h, base + d * h
    turn = 0 if d < 0 else 1
    hook = 'M%s %sA%s %s 0 0 %d %s %sL%s %s' % (n(x), n(bottom), n(r), n(r), turn, n(x + r), n(bottom + d * r), n(x + r), n(top))
    return [line(x, base, x, top, 'line', SIGN), P(hook, 'line', None, SIGN)]


def _both(sign, h):
    """The sign on both sides of a reference line through the middle."""
    return _ref(32) + sign(32, h, -1) + sign(32, h, 1)


def _single(sign, h=34.0, base=50.0):
    return _ref(base) + sign(base, h, -1)


def _round_face(foot, base, r, side):
    """A round edge: a quarter circle from its foot on the line, rising away to `side`."""
    out = foot + side * r
    return P('M%s %sA%s %s 0 0 %d %s %s' % (n(foot), n(base), n(r), n(r), 1 if side > 0 else 0, n(out), n(base - r)), 'line', None, SIGN)


def _flare_v():
    return _ref(48) + [_round_face(27.5, 48, 21, -1), _round_face(36.5, 48, 21, 1)]


def _flare_bevel():
    return _ref(48) + [line(18, 48, 18, 20, 'line', SIGN), _round_face(27, 48, 25, 1)]


def _fillet(x=17.0, base=50.0, leg=32.0):
    return [poly([(x, base - leg), (x + leg, base), (x, base)], True, 'line', None, SIGN)]


def _edge(base, h, d=-1, gap=11.0):
    return [line(CX + k * gap, base, CX + k * gap, base + d * h, 'line', SIGN) for k in (-1, 0, 1)]


def _plug(base, h, d=-1, w=17.0):
    return [poly([(CX - w, base), (CX - w, base + d * h), (CX + w, base + d * h), (CX + w, base)], stroke='line', width=SIGN)]


def _spot():
    return _ref(50) + [circle(CX, 35, 15, 'line', None, SIGN)]


def _seam():
    return _ref(54) + [circle(CX, 31, 15, 'line', None, SIGN), line(7, 26, 57, 26, 'line', 3.6), line(7, 36, 57, 36, 'line', 3.6)]


def _stud():
    k = 16 * math.sqrt(0.5)
    y = 34
    return _ref(50) + [circle(CX, y, 16, 'line', None, SIGN), line(CX - k, y - k, CX + k, y + k, 'line', 4), line(CX - k, y + k, CX + k, y - k, 'line', 4)]


def _surfacing():
    return _ref(44) + [arc(x, 44, 12, 180, 360, 'line', SIGN) for x in (20, 44)]


def _tack():
    """No standard sign exists: a seam running between two edges, held by two short solid beads."""
    beads = [P('M%s 32A8 8 0 0 1 %s 32A8 8 0 0 1 %s 32Z' % (n(x - 8), n(x + 8), n(x - 8)), None, 'line') for x in (16, 48)]
    return [line(5, 32, 59, 32, 'line', REF), line(5, 14, 59, 14, 'line', SIGN), line(5, 50, 59, 50, 'line', SIGN)] + beads


# ---- contour marks ----------------------------------------------------------------------------

def _mark(kind, face, tilt=0.0, half=13.0):
    """The finish's mark over the weld face at `face`; `tilt` turns it (degrees, clockwise on
    screen) from lying level above the sign to lying along a slanted face."""
    a = math.radians(tilt)
    tx, ty, ox, oy = math.cos(a), math.sin(a), math.sin(a), -math.cos(a)

    def at(t, o):
        return (face[0] + tx * t + ox * o, face[1] + ty * t + oy * o)

    def bow(t0, o0, t1, o1, r, sweep):
        (x0, y0), (x1, y1) = at(t0, o0), at(t1, o1)
        return P('M%s %sA%s %s 0 0 %d %s %s' % (n(x0), n(y0), n(r), n(r), sweep, n(x1), n(y1)), 'line', None, SIGN)

    rise = 7.5
    r = half * half / (2 * rise) + rise / 2
    if kind == 'none':
        return []
    if kind == 'flat':
        return [poly([at(-half, 11), at(half, 11)], stroke='line', width=SIGN)]
    if kind == 'convex':
        return [bow(-half, 8.5, half, 8.5, r, 1)]
    if kind == 'concave':
        return [bow(-half, 16.5, half, 16.5, r, 0)]
    if kind == 'blended':
        # ISO 2553's sign for toes blended smoothly: two cups towards the face, a stem between them
        c = half / 2
        return [bow(-half, 14, 0, 14, c, 0), bow(0, 14, half, 14, c, 0), poly([at(0, 14), at(0, 23)], stroke='line', width=SIGN)]
    raise KeyError(kind)


def _contour(sign, kind):
    if sign == 'fillet':
        return _fillet(9, 57, 36) + _mark(kind, (27, 39), 45)
    base = _ref(57)
    if sign == 'butt':
        return base + _v(57, 26, -1) + _mark(kind, (CX, 31))
    if sign == 'edge':
        return base + _edge(57, 24, gap=10.0) + _mark(kind, (CX, 33))
    if sign == 'plug':
        return base + _plug(57, 20) + _mark(kind, (CX, 37))
    raise KeyError(sign)


# ---- the side of the joint --------------------------------------------------------------------

def _side(which):
    """An arrowed reference line; ISO 2553 system A's dashed line stands for the other side."""
    leader = [line(6, 56, 19, 30, 'line', REF), arrow_head(6, 56, 116, 8, 'line', REF)]
    out = leader + [line(19, 30, 60, 30, 'line', REF)]
    above = [poly([(30, 6), (30, 30), (54, 30)], True, 'line', 'line', REF)]
    if which == 'both':
        return out + above + [poly([(30, 54), (30, 30), (54, 30)], True, 'line', 'line', REF)]
    out += dashed(22, 38, 60, 38, 6, 5.5, 'line', REF)
    if which == 'arrow':
        return out + above
    return out + [poly([(30, 62), (30, 38), (54, 38)], True, 'line', 'line', REF)]


def _face_standard():
    """The fillet between its two plates, solid: a bead with no finish asked for."""
    return [line(8, 8, 8, 56, 'line', 4.4), line(8, 56, 56, 56, 'line', 4.4), poly([(8, 24), (40, 56), (8, 56)], True, 'line', 'line', 4.4)]


MASTERS = {
    'weld_symbol_square': partial(_single, _square, 32.0),
    'weld_symbol_v': partial(_single, _v),
    'weld_symbol_bevel': partial(_single, _bevel),
    'weld_symbol_u': partial(_single, _u, 36.0),
    'weld_symbol_j': partial(_single, _j, 36.0),
    'weld_symbol_y': partial(_single, _y, 36.0),
    'weld_symbol_hy': partial(_single, _hy, 36.0),
    'weld_symbol_x': partial(_both, _v, 24.0),
    'weld_symbol_k': partial(_both, _bevel, 24.0),
    'weld_symbol_uu': partial(_both, _u, 26.0),
    'weld_symbol_jj': partial(_both, _j, 26.0),
    'weld_symbol_flare_bevel': _flare_bevel,
    'weld_symbol_flare_v': _flare_v,
    'weld_symbol_fillet': lambda: _ref(50) + _fillet(),
    'weld_symbol_edge': lambda: _ref(50) + _edge(50, 32),
    'weld_symbol_plug': lambda: _ref(46) + _plug(46, 24),
    'weld_symbol_spot': _spot,
    'weld_symbol_seam': _seam,
    'weld_symbol_stud': _stud,
    'weld_symbol_surfacing': _surfacing,
    'weld_symbol_tack': _tack,
    'weld_side_arrow': partial(_side, 'arrow'),
    'weld_side_other': partial(_side, 'other'),
    'weld_side_both': partial(_side, 'both'),
    'weld_face_standard': _face_standard,
}
for _sign, _kinds in (('fillet', ('none', 'flat', 'convex', 'concave', 'blended')), ('butt', ('none', 'flat', 'convex', 'concave', 'blended')),
                      ('edge', ('none', 'flat', 'convex')), ('plug', ('none', 'flat', 'convex', 'concave'))):
    for _kind in _kinds:
        MASTERS['weld_contour_%s_%s' % (_sign, _kind)] = partial(_contour, _sign, _kind)
