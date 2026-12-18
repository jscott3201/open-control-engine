"""An independent oracle for the held-input PID step, event by event.

Every constant is an exact rational. The exponentials are decimal, the closed forms are the
textbook ones in the original variables (the excess at a limit is a constant plus two
exponentials), and the run follows one regime piece after another until the step is used up.

It shares nothing with ``listing.py``: no exponent-separated products, no scaled excess, no
phase plan, no extremum test, no bound on the number of events, no prescale. A sign is
certified: it is accepted only when the value exceeds the rounding of its own largest term,
and the precision climbs a ladder until it does. A sign still uncertain at the top of the
ladder counts as "not yet", and an event count at the cap is an error, not a result.

Standard library only.
"""

from decimal import Context, Decimal, localcontext
from fractions import Fraction

LADDER = (60, 120, 240, 480, 960, 1920, 3840, 7680)
GUARD = 30          # decimal digits kept in hand for the rounding of an exponent
T_DIGITS = 60       # digits carried by an instant
ROOT_DIGITS = 45    # relative accuracy of a located instant
VALUE_DIGITS = 160  # precision of a carried value
SETTLE = Decimal(3000000)  # time constants after which the sign of an excess cannot change


def _ctx(prec):
    return Context(prec=prec, Emax=999999999999999999, Emin=-999999999999999999, traps=[])


_TCTX = _ctx(T_DIGITS)


def _dec(fr, ctx):
    return ctx.divide(Decimal(fr.numerator), Decimal(fr.denominator))


EVENT_CAP = 24      # far above the four the proof allows; reaching it is an error


class Piecewise:
    """One step of one controller, followed piece by piece."""

    def __init__(self, with_i, with_d, k, ti, td, ni, nd, y_min, y_max, e, x_i, x_d, h):
        fr = Fraction
        self.has_d = with_d
        self.has_i = with_i
        self.k, self.ti, self.ni = fr(k), fr(ti), fr(ni)
        self.e = fr(e)
        self.t_i = self.ti * self.ni                      # T
        self.r = self.k * self.e / self.ti                # integral rate
        self.c = self.r * self.t_i                        # steady excess
        self.p = self.k * self.e
        self.y_min, self.y_max = fr(y_min), fr(y_max)
        self.x_i0 = fr(x_i)
        self.h = fr(h)
        if self.has_d:
            self.tau = fr(td) / fr(nd)
            self.x_d0 = fr(x_d)
            self.d0 = self.k * fr(nd) * (self.e - self.x_d0)
            self.resonant = self.tau == self.t_i
        else:
            self.tau = None
            self.x_d0 = fr(0)
            self.d0 = fr(0)
            self.resonant = False
        self._cache = {}

    # --- constants at a precision -------------------------------------------------------------
    def _k(self, prec):
        got = self._cache.get(prec)
        if got is None:
            ctx = _ctx(prec)
            got = {"ctx": ctx, "T": _dec(self.t_i, ctx), "r": _dec(self.r, ctx), "c": _dec(self.c, ctx)}
            if self.has_d:
                got["tau"] = _dec(self.tau, ctx)
                if not self.resonant:
                    got["gap"] = _dec(self.tau - self.t_i, ctx)
            slow = max(got["T"], got["tau"]) if self.has_d else got["T"]
            got["settle"] = _TCTX.multiply(slow, SETTLE)
            self._cache[prec] = got
        return got

    @staticmethod
    def _decay(ctx, t, const):
        return ctx.exp(-ctx.divide(t, const))

    @staticmethod
    def _rise(ctx, t, const):
        """1 - exp(-t/const), by its series when the argument is small."""
        x = ctx.divide(t, const)
        if x == 0:
            return Decimal(0)
        if x >= Decimal("0.001"):
            return ctx.subtract(Decimal(1), ctx.exp(-x))
        total = Decimal(0)
        term = x
        n = 1
        floor = ctx.multiply(x, Decimal(10) ** -(ctx.prec + 5))
        while abs(term) > floor:
            total = ctx.add(total, term)
            n += 1
            term = ctx.divide(ctx.multiply(-term, x), Decimal(n))
        return total

    # --- the two families of functions, each returned with the size of its largest term --------
    def between(self, prec, w_minus_l, d_s, t):
        """w(t) - L between the limits, from w(0) - L = w_minus_l (a Decimal) and derivative term d_s."""
        kk = self._k(prec)
        ctx = kk["ctx"]
        rt = ctx.multiply(kk["r"], t)
        val = ctx.add(w_minus_l, rt)
        big = max(abs(w_minus_l), abs(rt))
        if self.has_d and d_s != 0:
            fall = ctx.multiply(d_s, self._rise(ctx, t, kk["tau"]))
            val = ctx.subtract(val, fall)
            big = max(big, abs(fall))
        return val, big

    def between_slope(self, prec, d_s, t):
        kk = self._k(prec)
        ctx = kk["ctx"]
        val = kk["r"]
        big = abs(val)
        if self.has_d and d_s != 0:
            term = ctx.divide(ctx.multiply(d_s, self._decay(ctx, t, kk["tau"])), kk["tau"])
            val = ctx.subtract(val, term)
            big = max(big, abs(term))
        return val, big

    def _coeffs(self, kk, eps_s, d_s):
        ctx = kk["ctx"]
        if not (self.has_d and d_s != 0):
            return ctx.subtract(eps_s, kk["c"]), None
        if self.resonant:
            return ctx.subtract(eps_s, kk["c"]), None
        a_slow = ctx.divide(ctx.multiply(-d_s, kk["T"]), kk["gap"])      # coefficient of exp(-t/tau)
        a_fast = ctx.subtract(ctx.subtract(eps_s, kk["c"]), a_slow)     # coefficient of exp(-t/T)
        return a_fast, a_slow

    def limited(self, prec, eps_s, d_s, t):
        """The excess eps(t) at a limit, from eps(0) = eps_s and derivative term d_s."""
        kk = self._k(prec)
        ctx = kk["ctx"]
        t = min(t, kk["settle"])
        e_t = self._decay(ctx, t, kk["T"])
        a_fast, a_slow = self._coeffs(kk, eps_s, d_s)
        if self.has_d and d_s != 0 and self.resonant:
            lin = ctx.multiply(d_s, ctx.divide(t, kk["T"]))
            inner = ctx.subtract(a_fast, lin)
            t1 = ctx.multiply(inner, e_t)
            big = max(abs(kk["c"]), abs(ctx.multiply(a_fast, e_t)), abs(ctx.multiply(lin, e_t)))
            return ctx.add(kk["c"], t1), big
        with_d = a_slow is not None
        if ctx.divide(t, kk["T"]) >= 1 and (not with_d or ctx.divide(t, kk["tau"]) >= 1):
            # late: the exponentials themselves
            t1 = ctx.multiply(a_fast, e_t)
            val = ctx.add(kk["c"], t1)
            big = max(abs(kk["c"]), abs(t1))
            if with_d:
                t2 = ctx.multiply(a_slow, self._decay(ctx, t, kk["tau"]))
                val = ctx.add(val, t2)
                big = max(big, abs(t2))
            return val, big
        # early: the same function written with 1 - exp, which keeps its digits near t = 0
        g_t = self._rise(ctx, t, kk["T"])
        t0 = ctx.multiply(eps_s, e_t)
        t1 = ctx.multiply(kk["c"], g_t)
        val = ctx.add(t0, t1)
        big = max(abs(t0), abs(t1))
        if with_d:
            t2 = ctx.multiply(a_slow, ctx.subtract(g_t, self._rise(ctx, t, kk["tau"])))
            val = ctx.add(val, t2)
            big = max(big, abs(ctx.multiply(a_slow, g_t)))
        return val, big

    def limited_slope(self, prec, eps_s, d_s, t):
        kk = self._k(prec)
        ctx = kk["ctx"]
        t = min(t, kk["settle"])
        e_t = self._decay(ctx, t, kk["T"])
        a_fast, a_slow = self._coeffs(kk, eps_s, d_s)
        if self.has_d and d_s != 0 and self.resonant:
            lin = ctx.multiply(d_s, ctx.divide(t, kk["T"]))
            # d/dt [(A - D t/T) e^{-t/T}] = -(A - D t/T + D) e^{-t/T} / T
            inner = ctx.add(ctx.subtract(a_fast, lin), d_s)
            val = ctx.divide(ctx.multiply(-inner, e_t), kk["T"])
            big = max(abs(a_fast), abs(lin), abs(d_s)) * e_t / kk["T"]
            return val, big
        t1 = ctx.divide(ctx.multiply(-a_fast, e_t), kk["T"])
        val = t1
        big = abs(t1)
        if a_slow is not None:
            t2 = ctx.divide(ctx.multiply(-a_slow, self._decay(ctx, t, kk["tau"])), kk["tau"])
            val = ctx.add(val, t2)
            big = max(big, abs(t2))
        return val, big

    def d_at(self, prec, d_s, t):
        if not self.has_d or d_s == 0:
            return Decimal(0), Decimal(0)
        kk = self._k(prec)
        val = kk["ctx"].multiply(d_s, self._decay(kk["ctx"], t, kk["tau"]))
        return val, abs(val)

    # --- certified signs and values -----------------------------------------------------------
    @staticmethod
    def _sign(fn, *args):
        for prec in LADDER:
            val, big = fn(prec, *args)
            if big == 0:
                return 0
            if abs(val) > big * Decimal(10) ** (GUARD - prec):
                return 1 if val > 0 else -1
        return 0

    @staticmethod
    def _value(fn, *args):
        return fn(VALUE_DIGITS, *args)[0]

    # --- first instant in (0, rem] at which f has the sign `out` ---------------------------------
    def _first(self, f, slope, rem, out):
        def sgn(t):
            return self._sign(f, t)

        def dsgn(t):
            return self._sign(slope, t)

        pts = [rem]
        s0 = dsgn(Decimal(0))
        if s0 == 0:
            s0 = dsgn(_TCTX.multiply(rem, Decimal(10) ** -700))
        s1 = dsgn(rem)
        if s0 != 0 and s1 != 0 and s0 != s1:
            pts = [self._bisect(dsgn, Decimal(0), rem, s1), rem]
        lo = Decimal(0)
        for hi in pts:
            if sgn(hi) == out:
                return self._bisect(sgn, lo, hi, out)
            lo = hi
        return None

    @staticmethod
    def _bisect(sgn, lo, hi, out):
        """sgn(hi) == out; returns the upper end of a bracket of the first instant with that sign."""
        if lo == 0:
            # geometric search down to a point that does not have the sign yet
            floor = _TCTX.multiply(hi, Decimal(10) ** -700)
            step = 1
            probe = hi
            while True:
                nxt = max(_TCTX.multiply(probe, Decimal(10) ** -step), floor)
                if sgn(nxt) == out:
                    if nxt == floor:
                        return floor
                    probe = nxt
                    step *= 2
                else:
                    lo, hi = nxt, probe
                    break
        while _TCTX.divide(hi, lo) > 4:
            mid = _TCTX.sqrt(_TCTX.multiply(lo, hi))
            if sgn(mid) == out:
                hi = mid
            else:
                lo = mid
        tol = Decimal(10) ** -ROOT_DIGITS
        while _TCTX.subtract(hi, lo) > _TCTX.multiply(hi, tol):
            mid = _TCTX.divide(_TCTX.add(lo, hi), Decimal(2))
            if not (lo < mid < hi):
                break
            if sgn(mid) == out:
                hi = mid
            else:
                lo = mid
        return hi

    # --- the run ------------------------------------------------------------------------------
    def run(self):
        """Run under a wide-exponent context: bare operators on Decimals use the thread's context."""
        with localcontext(_ctx(T_DIGITS)):
            return self._run()

    def _run(self):
        """Returns (x_i, x_d, events, regime, margin): exact-to-40-digits states as Decimals, the
        number of regime changes, the final regime (1, 0, -1, or None for equal limits) and the
        distance of the final unlimited output from the nearer limit."""
        c80 = _ctx(400)
        h = _dec(self.h, _TCTX)
        x_d = None
        if self.has_d:
            x_d = self._value(self._xd, h)
        if not self.has_i:
            return None, x_d, 0, None, None
        p = _dec(self.p, c80)
        y_max = _dec(self.y_max, c80)
        y_min = _dec(self.y_min, c80)
        lim = {1: y_max, -1: y_min}
        x = _dec(self.x_i0, c80)
        d = _dec(self.d0, c80)
        w = c80.add(c80.add(p, d), x)
        if self.y_min == self.y_max:
            eps0 = c80.subtract(w, y_max)
            eps1 = self._value(self.limited, eps0, d, h)
            d1 = self._value(self.d_at, d, h)
            x1 = _ctx(400).subtract(_ctx(400).subtract(_ctx(400).add(y_max, eps1), p), d1)
            return x1, x_d, 0, None, None
        # start regime; a start exactly on a limit goes by the direction of motion
        if w > y_max:
            reg = 1
        elif w < y_min:
            reg = -1
        else:
            reg = 0
            s = self._sign(self.between_slope, d, Decimal(0))
            if s == 0:
                s = (d > 0) - (d < 0)
            if w == y_max and s > 0:
                reg = 1
            elif w == y_min and s < 0:
                reg = -1
        t_used = Decimal(0)
        events = 0
        big = _ctx(400)
        for _ in range(EVENT_CAP + 1):
            rem = _TCTX.subtract(h, t_used)
            if rem <= 0:
                break
            if reg == 0:
                cands = []
                for side in (1, -1):
                    wm = big.subtract(w, lim[side])
                    f = lambda prec, t, wm=wm, d=d: self.between(prec, wm, d, t)
                    sl = lambda prec, t, d=d: self.between_slope(prec, d, t)
                    tx = self._first(f, sl, rem, side)
                    if tx is not None:
                        cands.append((tx, side))
                if not cands:
                    x = big.add(x, self._value(self._ramp, rem))
                    d = self._value(self.d_at, d, rem)
                    w = big.add(big.add(p, d), x)
                    t_used = h
                    break
                tx, side = min(cands)
                d = self._value(self.d_at, d, tx)
                w = lim[side]
                x = big.subtract(big.subtract(w, p), d)
                reg = side
                events += 1
                t_used = _TCTX.add(t_used, tx)
            else:
                eps0 = big.subtract(w, lim[reg])
                f = lambda prec, t, eps0=eps0, d=d: self.limited(prec, eps0, d, t)
                sl = lambda prec, t, eps0=eps0, d=d: self.limited_slope(prec, eps0, d, t)
                tx = self._first(f, sl, rem, -reg)
                if tx is None:
                    eps1 = self._value(self.limited, eps0, d, rem)
                    d = self._value(self.d_at, d, rem)
                    w = big.add(lim[reg], eps1)
                    x = big.subtract(big.subtract(w, p), d)
                    t_used = h
                    break
                d = self._value(self.d_at, d, tx)
                w = lim[reg]
                x = big.subtract(big.subtract(w, p), d)
                reg = 0
                events += 1
                t_used = _TCTX.add(t_used, tx)
        else:
            raise RuntimeError("event cap reached before the end of the step")
        margin = min(abs(big.subtract(w, y_max)), abs(big.subtract(w, y_min)))
        return x, x_d, events, reg, margin

    def _ramp(self, prec, t):
        kk = self._k(prec)
        val = kk["ctx"].multiply(kk["r"], t)
        return val, abs(val)

    def _xd(self, prec, t):
        kk = self._k(prec)
        ctx = kk["ctx"]
        e = _dec(self.e, ctx)
        x0 = _dec(self.x_d0, ctx)
        term = ctx.multiply(ctx.subtract(x0, e), self._decay(ctx, t, kk["tau"]))
        return ctx.add(e, term), max(abs(e), abs(term))
