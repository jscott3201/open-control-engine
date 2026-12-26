#!/usr/bin/env python3
"""Derive CoolingCoilValve's valve signal, frame by frame, for inputs that take every branch.

    python3 -I derive_valve.py > valve_oracle.txt

Run by hand from this directory (the README beside it has the command); no test runs it. It
shares no code with the crate, the engine or the authored `cooling_coil_valve.oce`. The sequence
is written out here from the vendored Modelica sources, read directly:

- `CoolingCoilValve.mo` (Buildings.Utilities.Plotters.Examples.BaseClasses) for the wiring and
  the parameter bindings, evaluated in f64 in the order the source writes them;
- the CDL blocks it instantiates, under `third_party/modelica-buildings-cdl/Buildings/Controls/
  OBC/CDL/`: `Reals/PIDWithReset.mo` (PI: `e = revAct/r*u_s - revAct/r*u_m`, `yP = k*e`,
  `yUnl = yP + I`, `y = min(yMax, max(yMin, yUnl))`, `der(I) = k/Ti*(e - (yUnl - y)/(k*Ni))`,
  and at a `trigger` event `I := y_reset - yP`), `Reals/Line.mo` (`b = (f2-f1)/(x2-x1)`,
  `a = f2 - b*x2`, `y = a + b*min(x2, max(x1, u))`), `Reals/Hysteresis.mo`
  (`y = not pre(y) and u > uHigh or pre(y) and u >= uLow`, `pre(y)` false at the start),
  `Logical/Change.mo` (`y = change(u)`, `pre(u)` false at the start), `Logical/And.mo`,
  `Reals/Min.mo`, `Reals/Multiply.mo`, `Conversions/BooleanToReal.mo` and
  `Reals/Sources/Constant.mo`.

Time is discrete, as the engine's is: each row of the input table is one frame. The integral is
the exact answer of the source's equation for the error of a frame held until the next one, which
is how the engine runs a continuous block (`docs/design/block-wise-hold.md`). It is worked out here
from the equation, in 60-digit decimal arithmetic. With `T = Ti*Ni`, `w` the distance of `yUnl`
past the limit in force and `c = k*Ni*e`:

- between the limits `der(I) = k/Ti*e`, a straight line, until `yUnl` meets a limit;
- at a limit `der(w) = (c - w)/T`, so `w` is `c + (w0 - c)*exp(-t/T)`, until `w` comes back to
  zero, which it does after `T*ln((w0 - c)/(-c))` where `c` points back into the range.

A frame emits from the integral at its own time, which is the answer over the interval behind it;
its own error acts from there on. A reset is applied at the event, as Modelica's
`when trigger then reinit(...)` is: at a frame after the first where the trigger is an event, the
integral is `y_reset - yP` from that frame's error, whatever the interval gave. The trigger is
`Change(enable)`, a pulse that is true only at the instant of each change, so every frame where the
enable changes is an event, also a frame right after another change (the settled-value rule, issue
#800). The first frame is initialisation, where no `when` fires. OpenModelica runs the same model on
the same held inputs, and the README has that comparison.

The inputs are synthetic and in CDL units (K, the fan feedback as a fraction, as the port
takes it), chosen so that the valve signal goes through every branch the README lists: off
before the outdoor air first passes the cut-off, the PI controller active, the hysteresis
holding below the cut-off, the supply-air high limit cutting the signal (and the line clamped
at its lower end), the fan feedback hysteresis holding and then disabling, the fan status
disabling, the outdoor air below upstream's `uLow`, each re-enable resetting the integrator,
and the PI driven below `yMin` (its lower saturation, with the anti-windup acting) and back.
The last four frames, appended after the first 74, disable the valve for exactly one frame:
`Change` is true at the disable and again at the re-enable, two events, so the integrator resets
at both, as OpenModelica does.
Irregular frame steps exercise the time step. The PI's upper saturation at `yMax` is reached
under the high limit, where the line cuts it; the line's own upper clamp (`limitAbove`) can never
show in the valve signal, because the PI's output never exceeds `yMax = 1 = f2`, so only the
structural check sees that modifier.

Each output row is the frame's time, its five inputs, the valve signal as 16 hex digits of
bits and as `repr`, and the branch label. Outside the integral the arithmetic is f64, written as
the CDL sources write it, and the integral is rounded once, where the frame reads it. So the test
compares the engine bit for bit wherever no integral reaches the valve, and within 1e-15 elsewhere:
the engine rounds its integral at each frame. If an engine with a different grouping of the same
arithmetic leaves the bits, compare that frame within a stated bound too and record the largest
difference; never re-derive from the engine.
"""

import struct
from decimal import Decimal, getcontext

getcontext().prec = 60

# CoolingCoilValve.mo's parameters, its bindings in its order.
ALC_PROP_K = 1 / 100
ALC_INT_K = 0.5 / 100
ALC_K_UNIT_CONV = 9 / 5
T_OUT_COO_CUT = 50 * (5 / 9) - 32 * (5 / 9) + 273.15
T_OUT_DELTA = 2 * (5 / 9) - 32 * (5 / 9) + 273.15
FAN_FEE_CUT = 15 / 100
FAN_FEE_DELTA = 10 / 100
T_SUP_HIGH_LIM = 50 * (5 / 9) - 32 * (5 / 9) + 273.15
T_SUP_HIG_LIM = 42 * (5 / 9) - 32 * (5 / 9) + 273.15
INTERVAL = 15.0
REVERSE_ACTING = False
K = ALC_PROP_K * ALC_K_UNIT_CONV
TI = K * INTERVAL / (ALC_INT_K * ALC_K_UNIT_CONV)
U_MAX = 1.0
U_MIN = 0.0
# PIDWithReset's defaults that the instance does not set, and the ones it does.
R = 1.0
NI = 0.9
Y_MAX = 1.0
Y_MIN = 0.0
Y_RESET = 0.0
REV_ACT = 1.0 if REVERSE_ACTING else -1.0


def bits(value):
    return "{:016x}".format(struct.unpack("<Q", struct.pack("<d", value))[0])


def advance(integral, error, h):
    """The integral after `h` seconds with `error` held: the exact answer, one regime at a time."""
    y_p, rate = Decimal(K) * Decimal(error), Decimal(K) / Decimal(TI) * Decimal(error)
    time_constant = Decimal(TI) * Decimal(NI)
    beyond = Decimal(K) * Decimal(NI) * Decimal(error)
    left = Decimal(h)
    y = y_p + integral
    while left > 0:
        high, low = Decimal(Y_MAX), Decimal(Y_MIN)
        if y > high or (y == high and error > 0):
            limit, side = high, 1
        elif y < low or (y == low and error < 0):
            limit, side = low, -1
        else:
            limit = None
        if limit is None:
            if error == 0:
                break
            target = high if error > 0 else low
            until = (target - y) / rate
            if until >= left:
                y += rate * left
                break
            y = target
        else:
            w = y - limit
            back = beyond * side < 0
            until = time_constant * ((w - beyond) / -beyond).ln() if back else left
            if until >= left:
                y = limit + beyond + (w - beyond) * (-left / time_constant).exp()
                break
            y = limit
        left -= until
    return y - y_p


def scenario():
    """(t, TSup, TSupSet, TOut, uFanFee, uFanSta, branch) rows."""
    rows = []
    t = 0.0

    def add(n, step, t_sup, t_sup_set, t_out, fan_fee, fan_sta, branch):
        nonlocal t
        for _ in range(n):
            rows.append((t, t_sup, t_sup_set, t_out, fan_fee, fan_sta, branch))
            t += step

    add(5, 5.0, 288.0, 285.0, 280.0, 0.6, True, "off: the outdoor air has not passed the cut-off")
    add(12, 5.0, 288.0, 285.0, 290.0, 0.6, True, "pi: enabled, unlimited")
    add(3, 2.0, 287.0, 285.0, 290.0, 0.6, True, "pi: enabled, a 2 s step")
    add(2, 13.0, 284.0, 285.0, 290.0, 0.6, True, "pi: enabled, a 13 s step, error negative")
    add(5, 5.0, 288.0, 285.0, 270.0, 0.6, True, "pi: the hysteresis holds below the cut-off")
    add(6, 5.0, 281.0, 230.0, 290.0, 0.6, True, "limited: the supply-air high limit cuts the PI")
    add(3, 5.0, 277.0, 230.0, 290.0, 0.6, True, "limited: the line clamped at its lower end")
    add(4, 5.0, 288.0, 285.0, 290.0, 0.1, True, "pi: the fan feedback hysteresis holds")
    add(3, 5.0, 288.0, 285.0, 290.0, 0.03, True, "off: the fan feedback below its uLow")
    add(3, 5.0, 288.0, 285.0, 290.0, 0.12, True, "off: the fan feedback below its uHigh")
    add(4, 5.0, 288.0, 285.0, 290.0, 0.2, True, "pi: re-enabled, the integrator reset")
    add(3, 5.0, 288.0, 285.0, 290.0, 0.2, False, "off: the fan status false")
    add(4, 5.0, 288.0, 285.0, 290.0, 0.2, True, "pi: re-enabled by the fan status")
    add(3, 5.0, 288.0, 285.0, 20.0, 0.2, True, "off: the outdoor air below upstream's uLow")
    add(4, 5.0, 288.0, 285.0, 290.0, 0.2, True, "pi: re-enabled by the outdoor air")
    add(6, 5.0, 280.0, 290.0, 290.0, 0.2, True, "pi: saturated at yMin, the anti-windup acting")
    add(4, 5.0, 288.0, 285.0, 290.0, 0.2, True, "pi: recovering from the lower saturation")
    # Appended after the first 74 rows, which keep their times: a one-frame disable. `Change` is
    # an event at the disable (a reset while the valve is off) and again at the re-enable, the
    # next frame, so the integrator resets there too (issue #800).
    add(1, 5.0, 288.0, 285.0, 290.0, 0.2, False, "off: the fan status false for one frame")
    add(3, 5.0, 288.0, 285.0, 290.0, 0.2, True,
        "pi: re-enabled after one frame off, a second Change event resets again")
    return rows


def main():
    t_out_low = T_OUT_COO_CUT - T_OUT_DELTA
    fan_low = FAN_FEE_CUT - FAN_FEE_DELTA
    # Line higLim: (x1, f1) = (TSupMin.k, yCooValMin.k), (x2, f2) = (TSupMax.k, yCooValMax.k).
    x1, f1, x2, f2 = T_SUP_HIG_LIM, U_MIN, T_SUP_HIGH_LIM, U_MAX
    slope = (f2 - f1) / (x2 - x1)
    intercept = f2 - slope * x2
    t_out_thr = fan_thr = False  # Hysteresis pre(y) at the start
    enable_before = False  # Change pre(u) at the start
    integral = Decimal(0)  # IntegratorWithReset y_start = xi_start = 0
    before = None  # the last frame's time and error
    out = ["# derived by derive_valve.py from the vendored Modelica sources; never edited by hand",
           "# row: t, TSup, TSupSet, TOut, uFanFee, uFanSta, yCooVal bits, yCooVal, branch"]
    for t, t_sup, t_sup_set, t_out, fan_fee, fan_sta, branch in scenario():
        # Enable: the two hysteresis blocks, the two And blocks.
        t_out_thr = (not t_out_thr and t_out > T_OUT_COO_CUT) or (t_out_thr and t_out >= t_out_low)
        fan_thr = (not fan_thr and fan_fee > FAN_FEE_CUT) or (fan_thr and fan_fee >= fan_low)
        enable = (t_out_thr and fan_thr) and fan_sta
        change = enable != enable_before
        enable_before = enable
        # PI. The interval behind the frame, with the last frame's error; then a `Change` event
        # after the first frame resets the integral, before the PI emits. `Change` is a pulse:
        # every frame it is true is an event (issue #800).
        e = REV_ACT / R * t_sup_set - REV_ACT / R * t_sup
        y_p = K * e
        if before is not None:
            integral = advance(integral, before[1], t - before[0])
            if change:
                integral = Decimal(Y_RESET) - Decimal(y_p)
        before = (t, e)
        y_pi = min(Y_MAX, max(Y_MIN, y_p + float(integral)))
        # Downstream: BooleanToReal, Multiply, Line, Min.
        product = y_pi * (1.0 if enable else 0.0)
        limit = intercept + slope * min(x2, max(x1, t_sup))
        valve = min(product, limit)
        out.append("row\t{!r}\t{!r}\t{!r}\t{!r}\t{!r}\t{}\t{}\t{!r}\t{}".format(
            t, t_sup, t_sup_set, t_out, fan_fee, "true" if fan_sta else "false",
            bits(valve), valve, branch))
    print("\n".join(out))


if __name__ == "__main__":
    main()
