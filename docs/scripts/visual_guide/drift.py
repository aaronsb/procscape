"""Checks the values the sheets mirror against the viewer's Rust and WESL source.

Each mirrored value in values.py ends its line with `# path:SELECTOR`, the path
under crates/. Selectors, all read from the source text:

    NAME            a `const NAME: T = EXPR;`: a number, or a colour when EXPR
                    is a call holding three numbers
    NAME[]          every three-number group in `const NAME`'s value: a colour
                    list, or a list of strings when the value holds strings
    NAME(i)         the i-th number in the first bracketed group after NAME
    NAME(rgb)       the first three numbers there, as a colour
    NAME(grey)      the first number there, as a grey
    fn NAME         the right-hand sides of the match in `fn NAME`: colours,
                    or non-empty strings
    fn F/SELECTOR   any of the above, looked for only inside `fn F`

A number in EXPR may name another const in any mirrored file.
"""

import ast
import re

POINTER = re.compile(r"^([A-Z_][A-Z0-9_]*) = .*#\s*([\w./-]+\.(?:rs|wesl)):(.+?)\s*$")
NUMBER = r"(?<![\w.])(?:0x[0-9a-fA-F]+|\d+(?:\.\d+)?)"


def pointers(values_path):
    """(python name, file, selector) for every mirrored value, in file order."""
    out = []
    for line in values_path.read_text(encoding="utf-8").splitlines():
        m = POINTER.match(line)
        if m:
            out.append(m.groups())
    return out


def strip_comments(text):
    return re.sub(r"//[^\n]*", "", text)


def fn_body(text, name):
    m = re.search(rf"\bfn {re.escape(name)}\b[^{{]*\{{", text)
    if not m:
        return None
    depth, i = 1, m.end()
    while depth and i < len(text):
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        i += 1
    return text[m.end():i - 1]


def const_expr(text, name):
    m = re.search(rf"\bconst {re.escape(name)}\s*:[^=]*=\s*(.*?);", text, re.S)
    return m.group(1) if m else None


def evaluate(expr, lookup):
    """A Rust numeric expression: literals, + - * / <<, `as` casts, and other consts."""
    expr = re.sub(r"\bas\s+\w+", "", expr).strip()
    tree = ast.parse(expr, mode="eval")

    def ev(n):
        if isinstance(n, ast.Expression):
            return ev(n.body)
        if isinstance(n, ast.Constant) and isinstance(n.value, (int, float)):
            return n.value
        if isinstance(n, ast.Name):
            return lookup(n.id)
        if isinstance(n, ast.UnaryOp) and isinstance(n.op, ast.USub):
            return -ev(n.operand)
        if isinstance(n, ast.BinOp):
            a, b = ev(n.left), ev(n.right)
            ops = {ast.Add: a + b, ast.Sub: a - b, ast.Mult: a * b}
            if isinstance(n.op, ast.Div):
                return a / b
            if isinstance(n.op, ast.LShift):
                return int(a) << int(b)
            if type(n.op) in ops:
                return ops[type(n.op)]
        raise ValueError(f"cannot read {expr!r}")

    return ev(tree)


def numbers(text):
    return [int(x, 16) if x.startswith("0x") else float(x) for x in re.findall(NUMBER, text)]


def hexs(rgb):
    return "#" + "".join(f"{round(v):02x}" for v in rgb)


def group_after(text, token):
    """The first (...) or {...} group after `token`."""
    m = re.search(rf"\b{re.escape(token)}\b[^({{;]*[({{]", text)
    if not m:
        return None
    open_, close = text[m.end() - 1], {"(": ")", "{": "}"}[text[m.end() - 1]]
    depth, i = 1, m.end()
    while depth and i < len(text):
        depth += {open_: 1, close: -1}.get(text[i], 0)
        i += 1
    return text[m.end():i - 1]


def triples(text):
    """Every innermost bracket group holding three or four numbers, as a colour."""
    out = []
    for g in re.findall(r"[\[(]([^\[\]()]*)[\])]", text):
        ns = numbers(g)
        if len(ns) in (3, 4) and not re.search(r"[A-Za-z_]\w*\s*:", g):
            out.append(hexs(ns[:3]))
    return out


class Source:
    """The Rust and WESL files under crates/, read once each."""

    def __init__(self, crates):
        self.crates, self.files = crates, {}

    def text(self, path):
        if path not in self.files:
            self.files[path] = strip_comments((self.crates / path).read_text(encoding="utf-8"))
        return self.files[path]

    def const(self, name):
        for path in list(self.files):
            expr = const_expr(self.files[path], name)
            if expr is not None:
                return evaluate(expr, self.const)
        raise ValueError(f"no const {name} in the mirrored files")

    def read(self, path, selector, expected):
        text = self.text(path)
        scope = re.match(r"fn (\w+)/(.+)$", selector)
        if scope:
            text = fn_body(text, scope.group(1))
            if text is None:
                raise ValueError(f"no fn {scope.group(1)}")
            selector = scope.group(2)
        if selector.startswith("fn "):
            body = fn_body(text, selector[3:])
            if body is None:
                raise ValueError(f"no {selector}")
            arms = re.findall(r'=>\s*(\[[^\]]*\]|"[^"]*"|[^,\n]+)', body)
            if isinstance(expected, list) and expected and str(expected[0]).startswith("#"):
                return [c for arm in arms for c in triples(arm)]
            return [s for arm in arms for s in re.findall(r'"([^"]+)"', arm)]
        m = re.match(r"(\w+)(?:\((\w+)\)|(\[\]))?$", selector)
        if not m:
            raise ValueError(f"bad selector {selector!r}")
        name, arg, listed = m.groups()
        if listed:
            expr = const_expr(text, name)
            if expr is None:
                raise ValueError(f"no const {name}")
            strings = re.findall(r'"([^"]*)"', expr)
            return strings if strings else triples(expr)
        if arg is not None:
            group = group_after(text, name)
            if group is None:
                raise ValueError(f"no {name}(...)")
            ns = numbers(group)
            if arg == "rgb":
                return hexs(ns[:3])
            if arg == "grey":
                return hexs([ns[0]] * 3)
            return ns[int(arg)]
        expr = const_expr(text, name)
        if expr is None:
            raise ValueError(f"no const {name}")
        if "(" in expr and isinstance(expected, str):
            return hexs(numbers(group_after(expr, expr.split("(")[0].split("::")[-1].strip()))[:3])
        return evaluate(expr, self.const)


def same(a, b):
    if isinstance(a, float) or isinstance(b, float):
        try:
            return abs(float(a) - float(b)) < 1e-6
        except (TypeError, ValueError):
            return False
    return a == b


def check(values_module, values_path, crates):
    """One message per mirrored value that disagrees with its source; empty when all agree."""
    src = Source(crates)
    entries = pointers(values_path)
    for _, path, _ in entries:
        src.text(path)
    problems = []
    for py_name, path, selector in entries:
        expected = getattr(values_module, py_name)
        try:
            found = src.read(path, selector, expected)
        except (OSError, ValueError, SyntaxError) as e:
            problems.append(f"{py_name}: cannot read {path}:{selector} ({e})")
            continue
        if isinstance(expected, list):
            ok = len(found) == len(expected) and all(same(a, b) for a, b in zip(expected, found))
        else:
            ok = same(expected, found)
        if not ok:
            problems.append(f"{py_name} = {expected!r} in values.py, but {path}:{selector} gives {found!r}")
    return problems
