"""Print the common form for Python files, from `ast` and `tokenize`. See ../../README.md."""

import ast
import io
import json
import os
import platform
import re
import sys
import threading
import tokenize
import warnings

FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef, ast.Lambda)
LOOPS = (ast.For, ast.AsyncFor, ast.While)
TRIES = (ast.Try, ast.TryStar)
COUNTS = ("ifs", "loops", "endless", "switches", "arms", "defaults", "ternaries", "handlers",
          "list_loops", "list_filters", "ands", "ors", "coalesces")
TEMPLATE_STARTS = {getattr(tokenize, name) for name in ("FSTRING_START", "TSTRING_START")}
TEMPLATE_ENDS = {getattr(tokenize, name) for name in ("FSTRING_END", "TSTRING_END")}


class Lines:
    """Line numbers of Python, which also ends a line at a lone CR, as numbers of line feeds."""

    def __init__(self, text):
        self.numbers = None
        if re.search(r"\r(?!\n)", text):
            self.numbers = [0, 1]
            for end in re.findall(r"\r\n|\r|\n", text):
                self.numbers.append(self.numbers[-1] + ("\n" in end))

    def number(self, line):
        return self.numbers[line] if self.numbers else line


def is_default(pattern):
    """A pattern that takes every value, by the rule of the language."""
    if isinstance(pattern, ast.MatchAs):
        return pattern.pattern is None or is_default(pattern.pattern)
    return isinstance(pattern, ast.MatchOr) and is_default(pattern.patterns[-1])


class Shape:
    """Functions with their decisions. `inside` is the record of the function around the node."""

    def __init__(self, text, lines):
        # `ast` gives `elif` and an `if` below `else:` the same tree; only the text differs.
        self.rows = [row.encode() for row in re.split(r"\r\n|\r|\n", text)]
        self.lines = lines
        self.found = []

    def add(self, inside, name, amount=1):
        if inside is not None:
            inside[name] += amount

    def open(self, inside, depth):
        if inside is not None:
            inside["depth"] = max(inside["depth"], depth + 1)
        return depth + 1

    def all(self, nodes, inside, owner, depth):
        for node in nodes:
            if node is not None:
                self.visit(node, inside, owner, depth)

    def visit(self, node, inside, owner, depth):
        if isinstance(node, FUNCTIONS):
            self.function(node, inside, owner, depth)
        elif isinstance(node, ast.ClassDef):
            self.all(node.decorator_list, inside, owner, depth)
            self.all([*node.type_params, *node.bases, *node.keywords, *node.body], inside, node.name, depth)
        elif isinstance(node, ast.If):
            self.chain(node, inside, owner, self.open(inside, depth))
        elif isinstance(node, ast.Match):
            self.match(node, inside, owner, self.open(inside, depth))
        else:
            if isinstance(node, (*LOOPS, *TRIES)):
                depth = self.open(inside, depth)
            self.simple(node, inside)
            self.all(ast.iter_child_nodes(node), inside, owner, depth)

    def simple(self, node, inside):
        if isinstance(node, LOOPS):
            self.add(inside, "loops")
        elif isinstance(node, ast.ExceptHandler):
            self.add(inside, "handlers")
        elif isinstance(node, ast.IfExp):
            self.add(inside, "ternaries")
        elif isinstance(node, ast.comprehension):
            self.add(inside, "list_loops")
            self.add(inside, "list_filters", len(node.ifs))
        elif isinstance(node, ast.BoolOp):
            self.add(inside, "ands" if isinstance(node.op, ast.And) else "ors", len(node.values) - 1)

    def function(self, node, inside, owner, depth):
        closure = isinstance(node, ast.Lambda)
        if not closure:
            self.all(node.decorator_list, inside, owner, depth)
        name = "" if closure else node.name
        record = {"kind": "function", "path": "", "first": self.lines.number(node.lineno),
                  "last": self.lines.number(node.end_lineno), "role": "closure" if closure else "function",
                  "name": name, "owner": owner, "decisions": 0, "depth": 0} | dict.fromkeys(COUNTS, 0)
        record["ways"] = 0
        # The bytes of a line up to the token, which `ast` counts, rise like its characters.
        self.found.append(((node.lineno, node.col_offset), record))
        decorators = set() if closure else set(node.decorator_list)
        rest = [child for child in ast.iter_child_nodes(node) if child not in decorators]
        self.all(rest, record, name or owner, 0)
        two_way = ("ifs", "loops", "ternaries", "list_loops", "list_filters")
        record["decisions"] = record.pop("ways") + sum(record[part] for part in two_way)

    def chain(self, node, inside, owner, depth):
        while True:
            self.add(inside, "ifs")
            self.all([node.test, *node.body], inside, owner, depth)
            rest = node.orelse
            if not (len(rest) == 1 and isinstance(rest[0], ast.If) and self.is_elif(rest[0])):
                break
            node = rest[0]
        self.all(rest, inside, owner, depth)

    def is_elif(self, node):
        return self.rows[node.lineno - 1][node.col_offset:].startswith(b"elif")

    def match(self, node, inside, owner, depth):
        defaults = sum(case.guard is None and is_default(case.pattern) for case in node.cases)
        self.add(inside, "switches")
        self.add(inside, "arms", len(node.cases))
        self.add(inside, "defaults", defaults)
        self.add(inside, "ways", len(node.cases) - bool(defaults))
        self.all([node.subject, *node.cases], inside, owner, depth)


def shape(text, tree, lines):
    walk = Shape(text, lines)
    walk.all(tree.body, None, "", 0)
    # `ast` keeps the parts of a node in its own order: the test before the body of `a if b else c`.
    return [record for _, record in sorted(walk.found, key=lambda one: one[0])]


def callee(node):
    """The names of a chain, and the line of the last one."""
    names, line = [], node.end_lineno
    while isinstance(node, ast.Attribute):
        names.append(node.attr)
        node = node.value
    names.append(node.id if isinstance(node, ast.Name) else "?")
    return ".".join(reversed(names)), line


def import_line(line, form, module, alias, level=0):
    name = alias.name if form == "from" else ""
    return {"kind": "import", "path": "", "line": line, "form": form, "module": module, "name": name,
            "alias": alias.asname or "", "level": level, "type_only": False}


def tree_facts(tree):
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                yield import_line(node.lineno, "import", alias.name, alias)
        elif isinstance(node, ast.ImportFrom):
            for alias in node.names:
                yield import_line(node.lineno, "from", node.module or "", alias, node.level)
        elif isinstance(node, ast.Call):
            text, line = callee(node.func)
            yield {"kind": "call", "path": "", "line": line, "form": "call", "callee": text,
                   "args": len(node.args) + len(node.keywords)}
        elif isinstance(node, ast.ClassDef):
            yield {"kind": "type", "path": "", "line": node.lineno, "form": "class", "name": node.name}
        elif isinstance(node, ast.TypeAlias):
            yield {"kind": "type", "path": "", "line": node.name.lineno, "form": "alias", "name": node.name.id}


def literals(text, source):
    """`text` has other line ends than `source`, but each character at the same place."""
    rows = [0]
    for row in text.split("\n"):
        rows.append(rows[-1] + len(row) + 1)

    def between(start, end):
        return source[rows[start[0] - 1] + start[1]:rows[end[0] - 1] + end[1]]

    starts = []
    for token in tokenize.generate_tokens(io.StringIO(text, newline="").readline):
        if token.type in TEMPLATE_STARTS:
            starts.append(token.start)
        elif token.type in TEMPLATE_ENDS:
            start = starts.pop()
            yield start[0], "template", between(start, token.end)
        elif token.type == tokenize.STRING:
            yield token.start[0], "text", between(token.start, token.end)
        elif token.type == tokenize.NUMBER:
            yield token.start[0], "number", token.string


def facts(text, tree, lines):
    found = list(tree_facts(tree))
    for record in found:
        record["line"] = lines.number(record["line"])
    # `tokenize` gets the text with each lone CR as a line feed, so its rows are those of `ast`.
    same_rows = re.sub(r"\r(?!\n)", "\n", text)
    for line, form, written in literals(same_rows, text):
        found.append({"kind": "literal", "path": "", "line": lines.number(line), "form": form, "text": written})
    return found


def read(root, path, mode):
    """The `file` line and what stands below it."""
    file = {"kind": "file", "path": path, "status": "refused", "line": 0, "reason": "", "utf8": True}
    try:
        with open(os.path.join(root, path), "rb") as source:
            data = source.read()
        try:
            data.decode()
        except UnicodeDecodeError:
            file["utf8"] = False
        encoding, _ = tokenize.detect_encoding(io.BytesIO(data).readline)
        text = data.decode(encoding)
        lines, tree = Lines(text), ast.parse(text)
        found = (facts if mode == "facts" else shape)(text, tree, lines)
    except SyntaxError as error:
        return file | {"line": error.lineno or 0, "reason": error.msg or "syntax error"}, []
    except (OSError, ValueError, RecursionError, MemoryError, tokenize.TokenError) as error:
        return file | {"reason": f"{type(error).__name__}: {error}"}, []
    return file | {"status": "read"}, [record | {"path": path} for record in found]


def main():
    if sys.argv[1:] == ["--version"]:
        print(f"ast of {platform.python_implementation()} {platform.python_version()}")
        return
    mode, root = sys.argv[1:]
    paths = [path.decode() for path in sys.stdin.buffer.read().split(b"\0") if path]
    for path in paths:
        file, found = read(root, path, mode)
        rows = [json.dumps(record, ensure_ascii=False, separators=(",", ":")) for record in (file, *found)]
        # A text in the source can hold half of a surrogate pair only as an escape, so this always encodes.
        sys.stdout.buffer.write("\n".join([*rows, ""]).encode())


def guarded():
    global failed
    main()
    failed = False


if __name__ == "__main__":
    warnings.simplefilter("ignore")
    # Long chains such as `a + b + ...` nest the tree as deep as they are long.
    sys.setrecursionlimit(200_000)
    threading.stack_size(512 << 20)
    failed = True
    worker = threading.Thread(target=guarded)
    worker.start()
    worker.join()
    sys.exit(failed)
