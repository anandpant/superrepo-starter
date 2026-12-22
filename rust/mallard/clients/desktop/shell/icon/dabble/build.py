"""Draw the working duck shown while Ask Bill waits: the app icon's duck, bottoms up, paddling.

python3 build.py [out dir]

Writes still.svg, left.svg and right.svg on the app icon's teal tile. Each frame swings the legs
about the hips, one foot kicking out as the other tucks in, and splashes on the kicking side. The
app cycles still, left, still, right; with reduced motion it shows still.svg alone. Shapes are
bold and few so the duck reads at 20 to 28 px.
"""
import math
import pathlib
import re
import sys

TILE = "#0e6b7a"
LAGOON = "#13a3a8"
REAR = "#fff7e2"
TAIL = "#1f4f3a"
FEET = "#ff8a2a"
SPLASH = "#ffffff"

LAGOON_PATH = "M-1 21q4-2.2 8.5 0t8.5 0t8.5 0t8.5 0V33H-1z"
REAR_PATH = "M7.6 22C7.6 15 11.2 11.2 16 9.6C20.8 11.2 24.4 15 24.4 22Z"
TAIL_PATH = "M14.4 11C13.4 6.8 16.4 4 19.8 5.4C17.6 5.9 16.6 7.9 17.4 10.4Z"
LEFT_LEG = "M12.4 14.4L8.6 8.2L10.4 7.2L14 13.4Z M8.9 9.4L4.4 7L6.2 4.2L8 6.8L9.4 3.8L11.2 8.2Z"
RIGHT_LEG = "M19.6 14.4L23.4 8.2L21.6 7.2L18 13.4Z M23.1 9.4L27.6 7L25.8 4.2L24 6.8L22.6 3.8L20.8 8.2Z"
LEFT_HIP = (13.2, 13.9)
RIGHT_HIP = (18.8, 13.9)
LEFT_SPLASH = "M3.4 21.6q2.6-1.6 5.2 0l-.3 1.3q-2.3-1.1-4.6 0z"
RIGHT_SPLASH = "M23.4 21.6q2.6-1.6 5.2 0l-.3 1.3q-2.3-1.1-4.6 0z"
FRAMES = {"still": (0, 0), "left": (-14, -6), "right": (6, 14)}


def turn(x, y, hip, angle):
    """The point rotated by `angle` degrees about the hip, clockwise as SVG draws it."""
    a = math.radians(angle)
    x, y = x - hip[0], y - hip[1]
    return hip[0] + x * math.cos(a) - y * math.sin(a), hip[1] + x * math.sin(a) + y * math.cos(a)


def leg(path, hip, angle):
    def point(m):
        x, y = turn(float(m[2]), float(m[3]), hip, angle)
        return f"{m[1]}{x:.2f} {y:.2f}"

    return f'<path d="{re.sub(r"([ML])(-?[\d.]+) (-?[\d.]+)", point, path)}" fill="{FEET}"/>'


def svg(name, left, right):
    splash = {"still": "", "left": LEFT_SPLASH, "right": RIGHT_SPLASH}[name]
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">'
        '<clipPath id="tile"><rect width="32" height="32" rx="7"/></clipPath>'
        f'<rect width="32" height="32" rx="7" fill="{TILE}"/>'
        '<g clip-path="url(#tile)">'
        f'<path d="{LAGOON_PATH}" fill="{LAGOON}"/>'
        f'{leg(LEFT_LEG, LEFT_HIP, left)}{leg(RIGHT_LEG, RIGHT_HIP, right)}'
        f'<path d="{REAR_PATH}" fill="{REAR}"/>'
        f'<path d="{TAIL_PATH}" fill="{TAIL}"/>'
        + (f'<path d="{splash}" fill="{SPLASH}"/>' if splash else "")
        + '</g></svg>\n'
    )


out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else pathlib.Path(__file__).parent)
for name, (left, right) in FRAMES.items():
    (out / f"{name}.svg").write_text(svg(name, left, right))
