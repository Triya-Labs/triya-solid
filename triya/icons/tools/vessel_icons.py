# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya Solid contributors
"""Icon masters for the Vessel tab: ids that only Triya's commands use (upstream draws none of them).

Each shows the thing its command works on (a vessel with 2:1 heads, a flanged nozzle on a shell, an
exchanger, a tubesheet, a drawing sheet) in grey, and what the command does to it in the accent.
Drawn from the commands' meaning; nothing is traced from another product's artwork.
"""
import math

from originals import arrow_head, line, n, poly, pts
from vocab import C, P

W = 3.0   # outlines
A = 3.6   # what the command makes or does
HALO = 9  # the gap a badge cuts into the drawing behind it


# ---- parts ------------------------------------------------------------------------------------

def shape(d, fill='p1', stroke='line', width=W):
    return [P(d, stroke=stroke, fill=fill, width=width)]


def box(x, y, w, h, fill='p1', stroke='line', width=W):
    return [poly([(x, y), (x + w, y), (x + w, y + h), (x, y + h)], True, stroke, fill, width)]


def disc(x, y, r, fill='p1', stroke='line', width=W):
    return [C(x, y, r, stroke=stroke, fill=fill, width=width)]


def hot(fn, *a, **kw):
    """The part in the accent colours."""
    return fn(*a, **{'fill': 'a1', 'stroke': 'a3', 'width': A, **kw})


def upright(x0, x1, t, b, h=None, **kw):
    """A vertical vessel: tangent lines at `t` and `b`, 2:1 heads."""
    r = (x1 - x0) / 2
    h = h or r * 0.62
    return shape('M%sA%s %s 0 0 1 %sL%sA%s %s 0 0 1 %sZ' % (pts((x0, t)), n(r), n(h), pts((x1, t)), pts((x1, b)), n(r), n(h), pts((x0, b))), **kw)


def lying(x0, x1, y0, y1, h=None, **kw):
    """A horizontal vessel: tangent lines at `x0` and `x1`."""
    r = (y1 - y0) / 2
    h = h or r * 0.62
    return shape('M%sL%sA%s %s 0 0 1 %sL%sA%s %s 0 0 1 %sZ' % (
        pts((x0, y0)), pts((x1, y0)), n(h), n(r), pts((x1, y1)), pts((x0, y1)), n(h), n(r), pts((x0, y0))), **kw)


def head(x0, x1, y, up=True, h=None, **kw):
    r = (x1 - x0) / 2
    h = h or r * 0.62
    return shape('M%sA%s %s 0 0 %d %sZ' % (pts((x0, y)), n(r), n(h), 1 if up else 0, pts((x1, y))), **kw)


def seams(x0, x1, *ys, stroke='line'):
    return [line(x0, y, x1, y, stroke, 2.2) for y in ys]


def skirt(cx, y, w=16, h=9, **kw):
    return shape('M%sL%sL%sL%sZ' % (pts((cx - w / 2, y)), pts((cx + w / 2, y)), pts((cx + w / 2 + 3, y + h)), pts((cx - w / 2 - 3, y + h))),
                 **{'fill': 'p3', **kw})


def nozzle(x, y, ang=0, length=9, flange=13, stroke='line', width=5.0):
    """A nozzle from the shell at (x, y) pointing along `ang` degrees: neck and flange."""
    c, s = math.cos(math.radians(ang)), math.sin(math.radians(ang))
    ex, ey = x + length * c, y + length * s
    f = flange / 2
    return [line(x, y, ex, ey, stroke, width), line(ex + f * s, ey - f * c, ex - f * s, ey + f * c, stroke, width)]


def halo(els):
    """The same strokes, wider, as a gap: keeps a badge clear of the drawing behind it."""
    return [type(e)(segs=e.segs, circle=e.circle, stroke='gap', fill='gap' if e.fill else None, width=(e.width or 0) + HALO) for e in els]


def over(base, top):
    return base + halo(top) + top


def plus(x=50, y=50, r=8.5):
    return [line(x - r, y, x + r, y, 'a3', 5), line(x, y - r, x, y + r, 'a3', 5)]


def go(x1, y1, x2, y2, size=9.5, width=5.0):
    ang = math.degrees(math.atan2(y2 - y1, x2 - x1))
    return [line(x1, y1, x2, y2, 'a3', width), arrow_head(x2, y2, ang, size, 'a3', width)]


def lens(x=43, y=41, r=11):
    k = r * math.sqrt(0.5)
    return disc(x, y, r, 'a1', 'a3', 4.2) + [line(x + k + 1, y + k + 1, x + k + 8.5, y + k + 8.5, 'a3', 6)]


def pencil(x=60, y=28, s=1.0):
    """A pencil writing towards the lower left; (x, y) is the top right corner of its body."""
    q = lambda a, b: (x + a * s, y + b * s)
    return [poly([q(-6, 0), q(0, 6), q(-19, 25), q(-28, 28), q(-25, 19)], True, 'a3', 'a1', A), line(*q(-11, 5), *q(-5, 11), 'a3', 3)]


def tick(x=48, y=48, r=11.5):
    return disc(x, y, r, 'a2', 'a3', 3) + [poly([(x - 5.2, y + 0.3), (x - 1.4, y + 4.2), (x + 5.6, y - 4)], stroke='gap', width=4)]


def sheet(x=10, y=5, w=36, h=54, fold=11):
    """A page with a folded corner."""
    return [poly([(x, y), (x + w - fold, y), (x + w, y + fold), (x + w, y + h), (x, y + h)], True, 'line', 'p1', W),
            poly([(x + w - fold, y), (x + w - fold, y + fold), (x + w, y + fold)], stroke='line', width=2.4)]


def rows(x0, x1, *ys, stroke='line', width=2.8):
    return [line(x0, y, x1, y, stroke, width) for y in ys]


def items(*ys, x=17, x1=39):
    """The rows of a parts list: item dot, text."""
    out = []
    for y in ys:
        out += [C(x + 1, y, 2.6, stroke=None, fill='a3'), line(x + 8, y, x1, y, 'line', 2.8)]
    return out


def exchanger(y0=20, y1=40, shell='p1', tubes=True):
    """A shell-and-tube exchanger from the side: channel, tubesheet flange, shell, bonnet, two nozzles."""
    m = (y0 + y1) / 2
    out = nozzle(20 + 4, y0, -90, 6, 10, width=4) + nozzle(29, y1, 90, 6, 10, width=4)
    out += lying(8, 54, y0, y1, 5, fill=shell)
    out += [line(16, y0 - 3.5, 16, y1 + 3.5, 'line', 4)]
    if tubes:
        out += [line(21, y, 53, y, 'a3', 2.8) for y in (m - 4.8, m, m + 4.8)]
    return out


def drawing(x=4, y=10, w=56, h=44):
    """A landscape drawing sheet with its title block."""
    return box(x, y, w, h) + box(x + w - 19, y + h - 11, 19, 11, 'p3', 'line', 2.6)


def holes(cx, cy, pitch, r, limit, fill='gap', stroke='a3', width=2.4):
    """Tube holes on a triangular pitch inside `limit`."""
    out = []
    k = pitch * math.sqrt(3) / 2
    for j in range(-6, 7):
        for i in range(-6, 7):
            x, y = (i + (0.5 if j % 2 else 0)) * pitch, j * k
            if math.hypot(x, y) <= limit:
                out.append(C(cx + x, cy + y, r, stroke=stroke, fill=fill, width=width))
    return out


def digit(d, x, y, s=1.0, stroke='line', width=3.0):
    """1, 2 or 3 in a box 6 wide and 9 high centred on (x, y)."""
    q = {1: [(-2, -2.6), (0.6, -4.5), (0.6, 4.5)],
         2: [(-2.8, -2.6), (-1.4, -4.4), (1.4, -4.4), (2.8, -2.4), (-2.8, 4.5), (3, 4.5)],
         3: [(-2.8, -4.5), (2.8, -4.5), (-0.2, -0.8), (2.6, 0.6), (2.6, 3), (0.8, 4.5), (-2.8, 4)]}[d]
    return [poly([(x + a * s, y + b * s) for a, b in q], stroke=stroke, width=width)]


# ---- create -----------------------------------------------------------------------------------

def new():
    v = skirt(25, 46, 15, 11) + nozzle(38, 25, 0, 8, 12, 'a3') + hot(upright, 11, 39, 16, 44) + seams(11, 39, 17, 43, stroke='a3')
    return over(v, plus(50, 49))


def template_new():
    page = [poly([(6, 5), (44, 5), (44, 59), (6, 59)], True, 'guide', 'p1', 2.6)]
    v = skirt(24, 42, 12, 9, stroke='a3', fill='a2') + nozzle(33, 24, 0, 5, 9, 'a3', 4) + hot(upright, 14, 34, 18, 40)
    return over(page + v, plus(50, 49))


def template_list():
    """Four kinds of vessel to start from: vertical, horizontal, conical bottom, sphere."""
    out = []
    for x, y in ((4, 4), (34, 4), (4, 34), (34, 34)):
        out += box(x, y, 26, 26, 'p1', 'line', 2.4)
    out += upright(12, 22, 11, 23, 3.4, fill='a1', stroke='a3', width=3)
    out += lying(41, 53, 12, 22, 3.4, fill='a1', stroke='a3', width=3)
    out += shape('M12 42A5 3.4 0 0 1 22 42L22 48L17 55L12 48Z', 'a1', 'a3', 3)
    return out + disc(47, 47, 7.4, 'a1', 'a3', 3)


def sample_open():
    """A vessel coming out of an open folder."""
    back = shape('M6 52L6 20L22 20L27 26L54 26L54 52Z', 'p2')
    v = nozzle(41, 20, 0, 6, 10, 'a3', 4) + hot(upright, 20, 42, 14, 46) + seams(20, 42, 15, stroke='a3')
    front = shape('M6 56L13 36L61 36L54 56Z', 'p1')
    return back + v + front


def sample_list():
    """A plant's skyline: a column, a drum and a sphere on one base line."""
    col = upright(6, 19, 10, 50, 5, fill='a1', stroke='a3', width=A) + seams(6, 19, 22, 34, stroke='a3')
    drum = upright(26, 40, 32, 50, 5)
    ball = [line(47, 44, 46, 56, 'line', W), line(57, 44, 58, 56, 'line', W)] + disc(52, 39, 8.5)
    return drum + ball + col + [line(3, 57, 61, 57, 'line', 4)]


def element_add():
    """A new course going between the two heads."""
    top = head(13, 51, 15.5, True, 10.5, fill='p2')
    bottom = head(13, 51, 48.5, False, 10.5, fill='p2')
    course = hot(box, 13, 22.5, 38, 19)
    mark = [line(26.5, 32, 37.5, 32, 'a3', 4.6), line(32, 26.5, 32, 37.5, 'a3', 4.6)]
    return top + bottom + course + mark


def flange_pair():
    """A girth flange pair between two courses, with its bolts."""
    shells = shape('M16 26L16 5L48 5L48 26Z', 'p1') + shape('M16 38L16 59L48 59L48 38Z', 'p1')
    rings = hot(box, 6, 22, 52, 8.4) + hot(box, 6, 33.6, 52, 8.4)
    bolts = [line(x, 16.5, x, 47.5, 'line', 3.6) for x in (11, 53)]
    return shells + rings + bolts


def datasheet():
    """A datasheet: the vessel's sketch over its rows."""
    return sheet(8, 4, 38, 56) + lying(17, 31, 15, 25, 3.6, fill='p3', width=2.6) + rows(15, 39, 34, 42, 50)


def datasheet_import():
    return over(datasheet(), go(60, 47, 39, 47))


def hx_new():
    return over(exchanger(13, 35), plus(51, 49))


def hx_types():
    """The three choices of a TEMA designation: front head, shell, rear head."""
    front = hot(shape, 'M17 18L10 18A7 13 0 0 0 10 46L17 46Z')
    shell = box(24, 18, 17, 28, 'p1') + [line(28, y, 37, y, 'line', 2.4) for y in (26, 32, 38)]
    rear = shape('M48 18L52 18A9 14 0 0 1 52 46L48 46Z', 'a2', 'a3', A)
    noz = nozzle(32.5, 18, -90, 6, 11, width=4) + nozzle(32.5, 46, 90, 6, 11, width=4)
    return noz + front + shell + rear


# ---- insert -----------------------------------------------------------------------------------

def _wall():
    """A piece of shell seen in section, on the left."""
    return shape('M6 4A62 62 0 0 1 6 60L18 60A74 74 0 0 0 18 4Z', 'p2')


def attachment_add():
    noz = hot(box, 22, 24, 20, 16) + shape('M42 14L50 14L50 50L42 50Z', 'a2', 'a3', A)
    return _wall() + noz + over([], plus(52, 53, 7.5))


def place():
    """A nozzle at the pointer, on its way to the shell."""
    noz = hot(box, 22, 16, 18, 13) + shape('M40 8L47 8L47 37L40 37Z', 'a2', 'a3', A)
    pointer = [poly([(38, 34), (38, 58), (44, 52.5), (48.5, 61), (53, 58.6), (48.8, 50.6), (56, 49.6)], True, 'line', 'p1', W)]
    return over(_wall() + noz, pointer)


def support_add():
    """A horizontal vessel on its two saddles."""
    saddle = lambda x: hot(shape, 'M%sL%sL%sL%sZ' % (pts((x - 5, 34)), pts((x + 5, 34)), pts((x + 7, 53)), pts((x - 7, 53))), fill='a1')
    base = [line(x - 9, 54, x + 9, 54, 'a3', 5) for x in (18, 46)]
    return saddle(18) + saddle(46) + lying(11, 53, 13, 39, 7) + [line(11, 14, 11, 38, 'line', 2.2), line(53, 14, 53, 38, 'line', 2.2)] + base


def _table(x=5, y=8, w=46, h=44):
    return (box(x, y, w, h) + [poly([(x, y), (x + w, y), (x + w, y + 11), (x, y + 11)], True, 'line', 'p3', W)]
            + rows(x, x + w, y + 22, y + 33, width=2.4) + [line(x + 15, y + 11, x + 15, y + h, 'line', 2.4), line(x + 30, y + 11, x + 30, y + h, 'line', 2.4)])


def tables_import():
    return over(_table(), go(50, 60, 50, 35))


# ---- modify -----------------------------------------------------------------------------------

def _ring_arrows(cx, cy, r, a0, a1, width=5):
    x0, y0 = cx + r * math.cos(math.radians(a0)), cy + r * math.sin(math.radians(a0))
    x1, y1 = cx + r * math.cos(math.radians(a1)), cy + r * math.sin(math.radians(a1))
    return [P('M%sA%s %s 0 0 1 %s' % (pts((x0, y0)), n(r), n(r), pts((x1, y1))), stroke='a3', width=width), arrow_head(x1, y1, a1 + 78, 9.5, 'a3', width)]


def regenerate():
    return upright(22, 42, 23, 41, 6.5) + seams(22, 42, 24, 40) + _ring_arrows(32, 32, 26, -150, -28) + _ring_arrows(32, 32, 26, 30, 152)


def _refresh(cx, cy, r):
    out = []
    for a in (-160, 20):
        x0, y0 = cx + r * math.cos(math.radians(a)), cy + r * math.sin(math.radians(a))
        x1, y1 = cx + r * math.cos(math.radians(a + 118)), cy + r * math.sin(math.radians(a + 118))
        out += [P('M%sA%s %s 0 0 1 %s' % (pts((x0, y0)), n(r), n(r), pts((x1, y1))), stroke='a3', width=4), arrow_head(x1, y1, a + 196, 7, 'a3', 4)]
    return out


def _plain(cx=24, w=26):
    x0, x1 = cx - w / 2, cx + w / 2
    return skirt(cx, 46, 14, 11) + nozzle(x1, 26, 0, 7, 11, width=4.4) + upright(x0, x1, 16, 44) + seams(x0, x1, 17, 43)


def change():
    return over(_plain(23), pencil(60, 27))


def datum():
    """The tangent line the vessel is measured from, with its datum triangle."""
    v = upright(12, 38, 17, 43, 9)
    base = [line(4, 43, 60, 43, 'a3', 4.4)]
    mark = [poly([(47, 31), (60, 31), (53.5, 40.5)], True, 'a3', 'a2', 3)]
    return v + seams(12, 38, 17) + base + mark


def move():
    """A nozzle sliding along the shell."""
    noz = hot(box, 20, 25, 16, 14) + shape('M36 17L43 17L43 47L36 47Z', 'a2', 'a3', A)
    return _wall() + noz + [line(55, 9, 55, 55, 'a3', 4.6), arrow_head(55, 8, -90, 8.5, 'a3', 4.6), arrow_head(55, 56, 90, 8.5, 'a3', 4.6)]


def copy():
    """A second nozzle like the first."""
    a = box(20, 11, 20, 9, 'p1') + box(40, 5, 7, 21, 'p3')
    b = hot(box, 20, 42, 20, 9) + shape('M40 36L47 36L47 57L40 57Z', 'a2', 'a3', A)
    return _wall() + a + b + [line(56, 17, 56, 40, 'guide', 3), arrow_head(56, 42, 90, 7, 'guide', 3)]


def pattern():
    """Nozzles around the shell in plan."""
    out = []
    for i in range(8):
        a = -90 + 45 * i
        c, s = math.cos(math.radians(a)), math.sin(math.radians(a))
        out += nozzle(32 + 17 * c, 32 + 17 * s, a, 9, 10.5, 'line' if i == 0 else 'a3', 4.2)
    return out + disc(32, 32, 16.5) + [C(32, 32, 2.6, stroke=None, fill='line')]


def mirror():
    """A nozzle and its mirror image across the centreline."""
    out = nozzle(22, 27, 180, 11, 17, width=5.4) + nozzle(42, 27, 0, 11, 17, 'a3', 5.4) + upright(19, 45, 17, 47, 8)
    return out + [line(32, 3, 32, 10, 'a3', 3.4), line(32, 17, 32, 27, 'a3', 3.4), line(32, 34, 32, 44, 'a3', 3.4), line(32, 51, 32, 61, 'a3', 3.4)]


def renumber():
    """Nozzles 1, 2, 3 in order."""
    out = _wall()
    for d, y in ((1, 12), (2, 32), (3, 52)):
        out += [line(21, y, 33, y, 'line', 4.6)] + disc(45, y, 9.2, 'a1', 'a3', 3) + digit(d, 45, y, 1.05, 'a3', 3)
    return out


def storage():
    """The vessel's data kept in the design file."""
    v = skirt(26, 38, 9, 7, width=2.6) + upright(18, 34, 21, 37, 5, width=2.8)
    disk = shape('M36 42L36 55A11 4.6 0 0 0 58 55L58 42Z', 'a1', None) + shape('M36 42A11 4.6 0 0 1 58 42A11 4.6 0 0 1 36 42Z', 'a2', 'a3', 3)
    disk += [P('M36 42L36 55A11 4.6 0 0 0 58 55L58 42', stroke='a3', width=3.4)]
    clear = [P('M36 42A11 4.6 0 0 1 58 42L58 55A11 4.6 0 0 1 36 55Z', stroke='gap', fill='gap', width=9)]
    return sheet(7, 4, 38, 56) + v + clear + disk


def hx_change():
    return over(exchanger(17, 39), pencil(61, 30, 0.95))


def hx_tubes():
    """Tubes: their ends and their length."""
    out = []
    for x, y, hotp in ((17, 40, False), (37, 45, False), (24, 23, True)):
        f, st = ('a1', 'a3') if hotp else ('p1', 'line')
        dx, dy = 20, -14
        k = 9
        ux, uy = 0.573 * k, 0.819 * k
        out += [poly([(x - ux, y - uy), (x - ux + dx, y - uy + dy), (x + ux + dx, y + uy + dy), (x + ux, y + uy)], True, st, f, W)]
        out += disc(x, y, k, f, st, W) + disc(x, y, 4.2, 'gap', st, 2.6)
    return out


def hx_bundle():
    """A U-tube bundle: tubesheet, tubes, baffles."""
    tubes = []
    for r in (4.5, 11, 17.5):
        tubes.append(P('M12 %sL40 %sA%s %s 0 0 1 40 %sL12 %s' % (n(32 - r), n(32 - r), n(r), n(r), n(32 + r), n(32 + r)), stroke='a3', width=3.2))
    baffles = [line(24, 10, 24, 41, 'line', 3.4), line(36, 23, 36, 54, 'line', 3.4)]
    return tubes + baffles + box(5, 7, 8, 50, 'p2')


def hx_baffles():
    """Segmental baffles, their cuts on opposite sides."""
    def cut(cx, cy, r, top, **kw):
        a = 32
        c, s = r * math.cos(math.radians(a)), r * math.sin(math.radians(a))
        y = cy - s if top else cy + s
        return shape('M%sA%s %s 0 1 %d %sZ' % (pts((cx - c, y)), n(r), n(r), 0 if top else 1, pts((cx + c, y))), **kw)
    back = cut(24, 29, 20, False, fill='p2')
    front = hot(cut, 39, 36, 21, True)
    tubes = [C(39 + x, 36 + y, 2.7, stroke='a3', fill='gap', width=2.2) for x, y in ((-10, 0), (0, 0), (10, 0), (-5, 9), (5, 9))]
    return over(back, front) + tubes


def hx_detail():
    """Half the bundle tube by tube, half as a plain solid."""
    left = shape('M32 6A26 26 0 0 0 32 58Z', 'p1')
    right = shape('M32 6A26 26 0 0 1 32 58Z', 'a2', 'a3', A)
    tubes = [C(x, y, 3, stroke='line', fill='gap', width=2.2) for x, y in ((25, 17), (16, 24.5), (25, 32), (14, 37), (25, 47), (17, 46))]
    return left + tubes + right


# ---- inspect ----------------------------------------------------------------------------------

def _elevation():
    """The vessel as a GA drawing shows it, with one dimension."""
    v = nozzle(30, 20.5, -90, 3.5, 7, 'a3', 2.6) + lying(16, 41, 21, 36, 4.5, fill='a1', stroke='a3', width=3)
    dim = [line(12, 45, 32, 45, 'line', 2.2), line(12, 41.5, 12, 48.5, 'line', 2.2), line(32, 41.5, 32, 48.5, 'line', 2.2)]
    return v + dim


def ga():
    return drawing() + _elevation()


def ga_update():
    return over(drawing() + _elevation(), _refresh(46, 46, 11.5))


def ga_export():
    return over(drawing(2, 6, 52, 42) + _shift(_elevation(), -3, -4), go(47, 38, 47, 60))


def _shift(els, dx, dy):
    return [e.moved(1.0, dx, dy) for e in els]


def bom():
    """The parts list beside the vessel it counts."""
    v = nozzle(20, 26, 0, 4, 8, width=3.6) + upright(4, 20, 18, 46, 5.5) + seams(4, 20, 19, 45)
    return v + box(30, 7, 30, 50, 'p1') + items(17, 27, 37, 47, x=35, x1=54)


def bom_export():
    return over(sheet(8, 4, 38, 56) + items(20, 29, 38, 47, x=15, x1=38), go(38, 43, 60, 43))


def weights():
    """A vessel with its centre of gravity."""
    v = skirt(32, 48, 18, 10) + upright(15, 49, 16, 46, 10)
    r = 9.5
    cg = disc(32, 31, r, 'gap', 'a3', 3) + [P('M32 31L32 %sA%s %s 0 0 1 %s 31Z' % (n(31 - r), n(r), n(r), n(32 + r)), stroke=None, fill='a3'),
                                             P('M32 31L32 %sA%s %s 0 0 1 %s 31Z' % (n(31 + r), n(r), n(r), n(32 - r)), stroke=None, fill='a3')]
    return v + cg


def _stock():
    """Material as it is bought: plate and pipe."""
    plate = [poly([(4, 24), (22, 11), (56, 11), (38, 24)], True, 'line', 'p1', W), poly([(4, 24), (38, 24), (38, 31), (4, 31)], True, 'line', 'p2', W),
             poly([(38, 24), (56, 11), (56, 18), (38, 31)], True, 'line', 'p3', W)]
    pipe = shape('M14 39L49 39A6 9 0 0 1 49 57L14 57Z', 'a1', 'a3', A) + shape('M14 39A6 9 0 0 1 14 57A6 9 0 0 1 14 39Z', 'gap', 'a3', A)
    return plate, pipe


def mto():
    plate, pipe = _stock()
    return plate + pipe


def mto_export():
    plate, pipe = _stock()
    return over(plate + pipe, go(38, 48, 60, 48))


def datasheet_export():
    return over(datasheet(), go(38, 47, 60, 47))


def step_export():
    """The vessel's parts, one file each."""
    x0, x1 = 6, 38
    parts = (head(x0, x1, 17, True, 11, fill='a1', stroke='a3', width=A) + box(x0, 24, 32, 14, 'p1') + head(x0, x1, 45, False, 11, fill='a1', stroke='a3', width=A))
    return parts + [e for y in (12, 31, 50) for e in go(46, y, 60, y, 6.5, 3.8)]


def inspect():
    return over(_plain(21), lens(42, 38))


def check():
    return over(_plain(23), tick(48, 47))


def hx_inspect():
    return over(exchanger(13, 35), lens(43, 41))


def hx_pull():
    """The bundle drawn out of its shell."""
    shell = shape('M30 16L6 16A4 14 0 0 0 6 44L30 44', 'p1')
    bundle = [line(22, y, 53, y, 'a3', 3) for y in (22, 30, 38)] + box(34, 19, 3.4, 22, 'p2', width=2.4) + hot(box, 50, 13, 7, 34, fill='a2')
    return shell + bundle + go(30, 56, 56, 56, 7.5, 4.4)


def hx_layout():
    """A tubesheet with its holes on a triangular pitch."""
    return disc(32, 32, 27, 'p1') + holes(32, 32, 13.4, 4.2, 20, 'a1', 'a3', 2.6)


MASTERS = {
    'vessel_new': new,
    'vessel_template_new': template_new,
    'vessel_template_list': template_list,
    'vessel_sample_open': sample_open,
    'vessel_sample_list': sample_list,
    'vessel_element_add': element_add,
    'vessel_flange_pair': flange_pair,
    'vessel_datasheet_import': datasheet_import,
    'vessel_attachment_add': attachment_add,
    'vessel_place': place,
    'vessel_support_add': support_add,
    'vessel_tables_import': tables_import,
    'vessel_regenerate': regenerate,
    'vessel_change': change,
    'vessel_datum': datum,
    'vessel_move': move,
    'vessel_copy': copy,
    'vessel_pattern': pattern,
    'vessel_mirror': mirror,
    'vessel_renumber': renumber,
    'vessel_storage': storage,
    'vessel_ga': ga,
    'vessel_ga_update': ga_update,
    'vessel_ga_export': ga_export,
    'vessel_bom': bom,
    'vessel_bom_export': bom_export,
    'vessel_weights': weights,
    'vessel_mto': mto,
    'vessel_mto_export': mto_export,
    'vessel_datasheet_export': datasheet_export,
    'vessel_step_export': step_export,
    'vessel_inspect': inspect,
    'vessel_check': check,
    'hx_new': hx_new,
    'hx_types': hx_types,
    'hx_change': hx_change,
    'hx_tubes': hx_tubes,
    'hx_bundle': hx_bundle,
    'hx_baffles': hx_baffles,
    'hx_detail': hx_detail,
    'hx_inspect': hx_inspect,
    'hx_pull': hx_pull,
    'hx_layout': hx_layout,
}

# Display titles: the commands' names.
TITLES = {
    'vessel_new': 'New vessel',
    'vessel_template_new': 'New vessel from template',
    'vessel_template_list': 'Vessel templates',
    'vessel_sample_open': 'Open sample vessel',
    'vessel_sample_list': 'Sample vessels',
    'vessel_element_add': 'Add element',
    'vessel_flange_pair': 'Insert girth flange pair',
    'vessel_datasheet_import': 'Import datasheet',
    'vessel_attachment_add': 'Add nozzle or attachment',
    'vessel_place': 'Place',
    'vessel_support_add': 'Add support',
    'vessel_tables_import': 'Import standard tables',
    'vessel_regenerate': 'Regenerate vessel',
    'vessel_change': 'Change vessel',
    'vessel_datum': 'Change datum',
    'vessel_move': 'Move attachment',
    'vessel_copy': 'Copy attachment',
    'vessel_pattern': 'Pattern attachments',
    'vessel_mirror': 'Mirror attachments',
    'vessel_renumber': 'Renumber nozzles',
    'vessel_storage': 'Vessel storage',
    'vessel_ga': 'Generate GA drawing',
    'vessel_ga_update': 'Update GA drawing',
    'vessel_ga_export': 'Export GA drawing',
    'vessel_bom': 'Vessel BOM and weights',
    'vessel_bom_export': 'Export BOM',
    'vessel_weights': 'Vessel weights and centre of gravity',
    'vessel_mto': 'Material take-off',
    'vessel_mto_export': 'Export material take-off',
    'vessel_datasheet_export': 'Export datasheet',
    'vessel_step_export': 'Export STEP per component',
    'vessel_inspect': 'Inspect vessel',
    'vessel_check': 'Check vessel',
    'hx_new': 'New exchanger',
    'hx_types': 'Exchanger types',
    'hx_change': 'Change exchanger',
    'hx_tubes': 'Tubes',
    'hx_bundle': 'Tube bundle',
    'hx_baffles': 'Baffles',
    'hx_detail': 'Bundle detail',
    'hx_inspect': 'Inspect exchanger',
    'hx_pull': 'Check bundle pull',
    'hx_layout': 'Tube layout',
}
