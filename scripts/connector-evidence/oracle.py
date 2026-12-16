"""Independent source reader for measured gains. Unknown encodings and guards fail closed."""

import collections
import json
import re
import struct
import sys
from pathlib import Path

base = Path("_proof/829")
out = Path(sys.argv[1]) if len(sys.argv) > 1 else base
assert out != base or not Path(".git").exists()
decoder = json.JSONDecoder()


def tokens(text):
    # Exact JSON substrings, including exponent spellings and escaped CURIEs.
    def skip(i):
        while text[i] in " \t\r\n,:":
            i += 1
        return i

    i = skip(0) + 1
    while True:
        key, i = decoder.raw_decode(text, skip(i))
        if key == "@graph":
            break
        _, i = decoder.raw_decode(text, skip(i))
    i = skip(i) + 1
    while text[skip(i)] != "]":
        i = skip(i) + 1
        fields = {}
        while text[skip(i)] != "}":
            key, i = decoder.raw_decode(text, skip(i))
            start = skip(i)
            _, i = decoder.raw_decode(text, start)
            fields[key] = text[start:i]
        yield fields
        i = skip(i) + 1


def active(nodes):
    # The measured documents use boolean parameter names, negation and enum equality.
    def guard(expr):
        if " or " in expr:
            clauses = [guard(s) for s in expr.split(" or ")]
            return any(clauses)
        if expr.startswith(("not ", "!")):
            return not guard(expr.removeprefix("not ").lstrip("!"))
        name, op, rhs = expr.partition(" == ")
        (value,) = [
            n["S231:value"]
            for s, n in nodes.items()
            if s.endswith("." + name) and "S231:value" in n
        ]
        if op:
            assert isinstance(value, str)
            return value == rhs
        assert isinstance(value, bool)
        return value

    removed = set()
    todo = [
        s
        for s, n in nodes.items()
        if n.get("S231:isConditionalComponent")
        and not guard(n["S231:conditionalExpression"])
    ]
    while todo:
        s = todo.pop()
        if s in removed:
            continue
        removed.add(s)
        for key in (
            "hasInput",
            "hasOutput",
            "hasInstance",
            "hasParameter",
            "hasConstant",
            "containsBlock",
        ):
            todo.extend(refs(nodes.get(s, {}), key))
    return removed


def refs(n, key):
    v = n.get("S231:" + key, [])
    return [r["@id"] for r in (v if isinstance(v, list) else [v])]


def source_graph(p):
    text = Path(p).read_bytes().decode()
    d = json.loads(text)
    ctx = d.get("@context", {})

    def expand(s):
        prefix, sep, local = s.partition(":")
        return ctx[prefix] + local if sep and prefix in ctx else ctx.get(s, s)

    nodes = {n["@id"]: n for n in d["@graph"]}
    inactive = active(nodes)
    removed = {expand(s) for s in inactive}
    adj = collections.defaultdict(set)
    decl = collections.defaultdict(dict)
    child = {s for n in nodes.values() for s in refs(n, "containsBlock")}
    roots = {s for s, n in nodes.items() if s not in child and refs(n, "containsBlock")}
    inputs = {expand(r) for s in roots for r in refs(nodes[s], "hasInput")}
    nested = {
        expand(r)
        for s in child
        if refs(nodes.get(s, {}), "containsBlock")
        for k in ["hasInput", "hasOutput"]
        for r in refs(nodes[s], k)
    }
    for n, raw in zip(d["@graph"], tokens(text), strict=True):
        name = expand(n["@id"])
        if name in removed:
            continue
        for target in refs(n, "isConnectedTo"):
            other = expand(target)
            if other not in removed:
                adj[name].add(other)
                adj[other].add(name)
        for k, v in n.items():
            local = expand(k).rsplit("#", 1)[-1].rsplit("/", 1)[-1]
            field = {"hasUnit": "unit", "hasQuantityKind": "quantity"}.get(local, local)
            if field not in ("unit", "quantity", "min", "max"):
                continue
            if isinstance(v, dict) and "@id" in v:
                expanded = expand(v["@id"])
            elif isinstance(v, dict):
                expanded = v.get("@value")
            else:
                expanded = v
            decl[name][field] = (k, raw[k], expanded, local == "hasQuantityKind")
    return adj, decl, inputs, nested, removed


def exact(field, x, integer):
    if field in ("min", "max"):
        if integer:
            assert re.fullmatch(r"-?\d+", str(x))
            return "i64:" + str(int(x))
        return "f64:" + struct.pack(">d", float(x)).hex()
    if field == "unit":
        for prefix in ["http://qudt.org/vocab/unit#", "http://qudt.org/vocab/unit/"]:
            if x.startswith(prefix):
                return {"UNITLESS": "1", "K": "K", "PA": "Pa"}[x[len(prefix) :]]
    return x


graphs = {}
for mode in ["R", "N", "RN", "Q", "RQ", "NQ", "RNQ"]:
    ledger = []
    for row in json.loads((base / (mode + ".changes.json")).read_text()):
        if not row["fields"]:
            continue
        p = row["path"]
        if p not in graphs:
            graphs[p] = source_graph(p)
        adj, decl, inputs, nested, removed = graphs[p]
        for i, k, v, before, after in row["fields"]:
            if before.startswith("root-"):
                iri = before.split(" ")[1]
            else:
                match = re.search(r'Some\("([^"]+)"\)', before)
                assert match, before
                iri = match.group(1)
            assert iri not in removed
            integer = "Integer(" in before
            expected = exact(k, json.loads(v[5:-1]), integer)
            seen = {iri}
            todo = [iri]
            while todo:
                for n in adj[todo.pop()] - seen:
                    seen.add(n)
                    todo.append(n)
            origins = []
            for s in sorted(seen):
                if k not in decl[s]:
                    continue
                key, token, expanded, kind = decl[s][k]
                if kind and "Q" not in mode:
                    continue
                if s in nested and "N" not in mode:
                    continue
                if "R" not in mode and ((s in inputs) != before.startswith("root-in ")):
                    continue
                value = exact(k, expanded, integer)
                origins.append(
                    {
                        "iri": s,
                        "key": key,
                        "token": token,
                        "expanded": expanded,
                        "exact": value,
                    }
                )
            if not origins or any(o["exact"] != expected for o in origins):
                print("MISMATCH", mode, p, i, k, iri, expected, origins)
            ledger.append(
                {
                    "path": p,
                    "index": i,
                    "target": iri,
                    "field": k,
                    "exact": expected,
                    "active_sources": origins,
                }
            )
    (out / (mode + ".sources.json")).write_text(json.dumps(ledger, indent=1))
(out / "inactive.json").write_text(
    json.dumps({p: sorted(g[-1]) for p, g in graphs.items() if g[-1]}, indent=1)
)
