# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Triya CAD 3D contributors
"""SVG path data to the masters' subset: absolute M L C Q A Z only, uniformly scaled and moved.

Every command of SVG 1.1 path data is read (relative or absolute M L H V C S Q T A Z); H and V
become L, S becomes C and T becomes Q with the reflected control point. Arcs keep their flags and
scale their radii, which is exact for a uniform scale.
"""
import re

_TOKEN = re.compile(r'[MmLlHhVvCcSsQqTtAaZz]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?')
_ARGS = {'M': 2, 'L': 2, 'H': 1, 'V': 1, 'C': 6, 'S': 4, 'Q': 4, 'T': 2, 'A': 7, 'Z': 0}


def _tokens(d):
    out = []
    pos = 0
    for m in _TOKEN.finditer(d):
        gap = d[pos:m.start()]
        if gap.strip(' ,\n\t\r'):
            raise ValueError('bad path data near %r' % d[pos:m.start() + 8])
        out.append(m.group(0))
        pos = m.end()
    if d[pos:].strip(' ,\n\t\r'):
        raise ValueError('bad path data tail %r' % d[pos:])
    return out


def parse(d):
    """Absolute segments: a list of (cmd, [floats]) with cmd in M L C Q A Z."""
    toks = _tokens(d)
    i = 0
    segs = []
    cx = cy = 0.0
    sx = sy = 0.0
    last_c = None  # last cubic control point (absolute) for S
    last_q = None  # last quadratic control point for T
    cmd = None
    while i < len(toks):
        t = toks[i]
        if t.isalpha():
            cmd = t
            i += 1
            if cmd in 'Zz':
                segs.append(('Z', []))
                cx, cy = sx, sy
                last_c = last_q = None
                continue
        elif cmd is None:
            raise ValueError('path data must start with a command')
        up = cmd.upper()
        rel = cmd.islower()
        n = _ARGS[up]
        if up == 'A':
            # Arc flags can be glued to the next number: read them character by character.
            vals = []
            while len(vals) < 7:
                if i >= len(toks):
                    raise ValueError('arc needs 7 numbers')
                tok = toks[i]
                if len(vals) in (3, 4) and len(tok) > 1 and tok[0] in '01' and not tok.startswith(('0.', '1.')):
                    vals.append(float(tok[0]))
                    toks[i] = tok[1:]
                    continue
                vals.append(float(tok))
                i += 1
        else:
            if i + n > len(toks):
                raise ValueError('command %s needs %d numbers' % (cmd, n))
            vals = [float(x) for x in toks[i:i + n]]
            i += n
        if up == 'M':
            x, y = vals
            if rel:
                x += cx; y += cy
            segs.append(('M', [x, y]))
            cx, cy = sx, sy = x, y
            cmd = 'l' if rel else 'L'  # implicit lineto after the first pair
            last_c = last_q = None
        elif up == 'L':
            x, y = vals
            if rel:
                x += cx; y += cy
            segs.append(('L', [x, y])); cx, cy = x, y; last_c = last_q = None
        elif up == 'H':
            x = vals[0] + (cx if rel else 0.0)
            segs.append(('L', [x, cy])); cx = x; last_c = last_q = None
        elif up == 'V':
            y = vals[0] + (cy if rel else 0.0)
            segs.append(('L', [cx, y])); cy = y; last_c = last_q = None
        elif up == 'C':
            x1, y1, x2, y2, x, y = vals
            if rel:
                x1 += cx; y1 += cy; x2 += cx; y2 += cy; x += cx; y += cy
            segs.append(('C', [x1, y1, x2, y2, x, y])); last_c = (x2, y2); last_q = None; cx, cy = x, y
        elif up == 'S':
            x2, y2, x, y = vals
            if rel:
                x2 += cx; y2 += cy; x += cx; y += cy
            x1, y1 = (2 * cx - last_c[0], 2 * cy - last_c[1]) if last_c else (cx, cy)
            segs.append(('C', [x1, y1, x2, y2, x, y])); last_c = (x2, y2); last_q = None; cx, cy = x, y
        elif up == 'Q':
            x1, y1, x, y = vals
            if rel:
                x1 += cx; y1 += cy; x += cx; y += cy
            segs.append(('Q', [x1, y1, x, y])); last_q = (x1, y1); last_c = None; cx, cy = x, y
        elif up == 'T':
            x, y = vals
            if rel:
                x += cx; y += cy
            x1, y1 = (2 * cx - last_q[0], 2 * cy - last_q[1]) if last_q else (cx, cy)
            segs.append(('Q', [x1, y1, x, y])); last_q = (x1, y1); last_c = None; cx, cy = x, y
        elif up == 'A':
            rx, ry, rot, large, sweep, x, y = vals
            if rel:
                x += cx; y += cy
            segs.append(('A', [abs(rx), abs(ry), rot, large, sweep, x, y])); cx, cy = x, y; last_c = last_q = None
    return segs


def transform(segs, s, tx, ty, flip_x=False, width=24.0):
    """Scale by `s`, then move by (tx, ty). `flip_x` mirrors about the vertical centre line of a
    `width`-wide box first (arcs swap their sweep)."""
    out = []
    for cmd, v in segs:
        v = list(v)
        if flip_x:
            if cmd == 'A':
                v[5] = width - v[5]
                v[4] = 1.0 - v[4]
                v[2] = -v[2]
            else:
                for k in range(0, len(v), 2):
                    v[k] = width - v[k]
        if cmd == 'A':
            rx, ry, rot, large, sweep, x, y = v
            out.append((cmd, [rx * s, ry * s, rot, large, sweep, x * s + tx, y * s + ty]))
        else:
            out.append((cmd, [(c * s + (tx if k % 2 == 0 else ty)) for k, c in enumerate(v)]))
    return out


def fmt_num(x):
    r = round(x, 2)
    if r == 0:
        r = 0.0
    s = ('%.2f' % r).rstrip('0').rstrip('.')
    return s if s not in ('-0', '') else '0'


def fmt(segs):
    parts = []
    for cmd, v in segs:
        if cmd == 'A':
            rx, ry, rot, large, sweep, x, y = v
            parts.append('A%s %s %s %d %d %s %s' % (fmt_num(rx), fmt_num(ry), fmt_num(rot), int(large), int(sweep), fmt_num(x), fmt_num(y)))
        elif cmd == 'Z':
            parts.append('Z')
        else:
            parts.append(cmd + ' '.join(fmt_num(c) for c in v))
    return ''.join(parts)


def bounds(segs):
    xs, ys = [], []
    for cmd, v in segs:
        if cmd == 'A':
            xs.append(v[5]); ys.append(v[6])
        else:
            xs.extend(v[0::2]); ys.extend(v[1::2])
    return (min(xs), min(ys), max(xs), max(ys)) if xs else (0, 0, 0, 0)
