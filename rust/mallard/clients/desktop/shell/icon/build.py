"""Build the Mallard app icon SVGs: "Bottoms up", a duck dabbling tail-up in a lagoon of data.

python3 build.py <out.svg> [margin=100] [kick=left|right]

The artwork is drawn on a 32-unit grid and placed inside Apple's continuous-corner tile on a
1024-unit canvas, `margin` units in from each edge; layers that run past the grid are clipped to
the tile. To change the icon, change the colours and layers below and rerun build.sh.

With `kick`, it draws a waddle frame for the empty result area: the legs swing about the hips by
the angles in KICKS, as the working duck's do, and only the kicking side splashes.
"""
import sys

TILE = "#0e6b7a"
# On the 32-unit grid, painted in order: (fill, path).
LAYERS = [
    ("#13a3a8", "M-1 20.5q4-2.2 8.5 0t8.5 0t8.5 0t8.5 0V33H-1z"),  # the lagoon
    ("#7fe0d6", "M7 25h3v8h-3zM12.5 23.5h3v9h-3zM18 26.5h3v6h-3zM23.5 24.5h3v8h-3z"),  # data under water
    ("#fff7e2", "M8.4 21.6C8.4 15.2 11.6 11.8 16 10.2C20.4 11.8 23.6 15.2 23.6 21.6Z"),  # the duck's rear
    ("#1f4f3a", "M14.6 11.4C13.8 7.6 16.4 5.2 19.4 6.4C17.4 6.8 16.6 8.6 17.4 10.8Z"),  # tail curl
    ("#ff8a2a", "M11.6 14.6L8.3 8.9L9.9 8L13 13.7ZM8.6 10L4.6 7.8L6.2 5.2L7.8 7.6L9 4.8L10.7 8.8Z", "left"),  # left foot
    ("#ff8a2a", "M20.4 14.6L23.7 8.9L22.1 8L19 13.7ZM23.4 10L27.4 7.8L25.8 5.2L24.2 7.6L23 4.8L21.3 8.8Z", "right"),  # right foot
    ("#ffffff", "M4.6 21.4q2.5-1.4 5 0l-.3 1.2q-2.2-1-4.4 0z", "left splash"),
    ("#ffffff", "M22.4 21.4q2.5-1.4 5 0l-.3 1.2q-2.2-1-4.4 0z", "right splash"),
]
HIPS = {"left": (12.3, 14.15), "right": (19.7, 14.15)}
KICKS = {"left": {"left": -14, "right": -6}, "right": {"left": 6, "right": 14}}

K = [  # Apple continuous-corner constants, as (u, v) multiples of r
    (1.52866483, 0.0),
    (1.08849323, 0.0), (0.86840689, 0.0), (0.63149399, 0.07491100),
    (0.37282392, 0.16905899), (0.16905899, 0.37282392), (0.07491100, 0.63149399),
    (0.0, 0.86840689), (0.0, 1.08849323), (0.0, 1.52866483),
]


def f(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def squircle(x, y, w, h, r):
    corners = [  # corner point, incoming dir, outgoing dir (clockwise)
        ((x + w, y), (1, 0), (0, 1)),
        ((x + w, y + h), (0, 1), (-1, 0)),
        ((x, y + h), (-1, 0), (0, -1)),
        ((x, y), (0, -1), (1, 0)),
    ]
    d = []
    for i, ((cx, cy), (ix, iy), (ox, oy)) in enumerate(corners):
        pts = [(cx - u * r * ix + v * r * ox, cy - u * r * iy + v * r * oy) for u, v in K]
        d.append(("M" if i == 0 else "L") + f"{f(pts[0][0])} {f(pts[0][1])}")
        for j in (1, 4, 7):
            a, b, c = pts[j], pts[j + 1], pts[j + 2]
            d.append(f"C{f(a[0])} {f(a[1])} {f(b[0])} {f(b[1])} {f(c[0])} {f(c[1])}")
    return "".join(d) + "Z"



def layer(fill, d, part, kick):
    if kick and part in HIPS:
        x, y = HIPS[part]
        return f'    <path d="{d}" fill="{fill}" transform="rotate({KICKS[kick][part]} {f(x)} {f(y)})"/>'
    if kick and part.endswith("splash") and not part.startswith(kick):
        return None
    return f'    <path d="{d}" fill="{fill}"/>'


def build(margin, kick=None):
    side = 1024 - 2 * margin
    scale = side / 32
    tile = squircle(margin, margin, side, side, side * 0.225)
    drawn = (layer(fill, d, part[0] if part else "", kick) for fill, d, *part in LAYERS)
    layers = "\n".join(line for line in drawn if line)
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <defs><clipPath id="tile"><path d="{tile}"/></clipPath></defs>
  <path d="{tile}" fill="{TILE}"/>
  <g clip-path="url(#tile)"><g transform="translate({f(margin)} {f(margin)}) scale({f(scale)})">
{layers}
  </g></g>
</svg>
"""


if __name__ == "__main__":
    out, *args = sys.argv[1:]
    params = dict(arg.split("=", 1) for arg in args)
    with open(out, "w") as fh:
        fh.write(build(float(params.get("margin", 100)), params.get("kick")))
