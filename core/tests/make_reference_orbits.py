"""Makes reference_orbits.csv: places on orbits, worked out with 50 digits.

It shares nothing with the Rust code: its own sine and cosine, and the equation
solved by halving a range. The Rust answers are compared with it.

    python make_reference_orbits.py > reference_orbits.csv
"""

from decimal import Decimal as D, getcontext

getcontext().prec = 60
PI = D("3.14159265358979323846264338327950288419716939937510582097494459")


def sin_cos(angle):
    """Both, from their endless sums."""
    angle = angle % (2 * PI)
    sin, cos, part, n = D(0), D(0), D(1), 0
    while abs(part) > D(10) ** -58 or n < 8:
        if n % 2 == 0:
            cos += part if n % 4 == 0 else -part
        else:
            sin += part if n % 4 == 1 else -part
        n += 1
        part = part * angle / n
    return sin, cos


def solve(mean, e):
    low, high = mean - 1, mean + 1
    for _ in range(185):  # 2 / 2^185 is under 1e-55
        middle = (low + high) / 2
        if middle - e * sin_cos(middle)[0] > mean:
            high = middle
        else:
            low = middle
    return (low + high) / 2


def place(a, e, tilt, node, end, phase, period, days):
    # D(float) is the exact value the computer holds, as the Rust code gets it.
    a, e, tilt, node, end, phase, period, days = map(
        D, (a, e, tilt, node, end, phase, period, days)
    )
    mean = (phase / 360 + days / period) % 1 * 2 * PI
    angle = solve(mean, e)
    sin, cos = sin_cos(angle)
    x, y = a * (cos - e), a * (1 - e * e).sqrt() * sin
    (sn, cn), (sw, cw), (si, ci) = (sin_cos(v * PI / 180) for v in (node, end, tilt))
    textbook = (
        (cn * cw - sn * sw * ci) * x + (-cn * sw - sn * cw * ci) * y,
        (sn * cw + cn * sw * ci) * x + (-sn * sw + cn * cw * ci) * y,
        sw * si * x + cw * si * y,
    )
    # Y is up in the engine; Z is up in the textbooks.
    return textbook[0], textbook[2], -textbook[1]


AU = 149597870.7
print("average_km,roundness,tilt,tilt_direction,orbit_direction,phase,orbit_days,days,x,y,z")
for e in (0.0, 0.0167, 0.2, 0.5, 0.79, 0.8, 0.9, 0.97, 0.99):
    for k, days in enumerate((0.0, 1.0, 91.3, 182.625, 364.99, -500.25, 36525.5, 1e6)):
        row = (AU, e, 12.5 * k, 47.0 * k, 33.0 * k + 5, 360.0 * k / 7, 365.25, days)
        print(",".join([repr(v) for v in row] + [f"{v:.30f}" for v in place(*row)]))
