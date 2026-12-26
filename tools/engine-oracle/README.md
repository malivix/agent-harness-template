# Second readers for the measure engine

Status: **Proposed** (agent)

The real parser of each language reads a folder and prints one common form. The engine's own readers are compared with it (experiment X1). This is a development tool. The runner never ships or calls it, and it shares no code with it.

| Language | Parser | Files |
| --- | --- | --- |
| `rust` | `syn` 3.0.10 | `.rs` |
| `go` | `go/parser` of the installed Go | `.go` |
| `python` | `ast` and `tokenize` of the Python that runs the tool | `.py`, `.pyi` |
| `typescript` | `typescript` 6.0.3, the last version with an API for JavaScript | `.ts`, `.mts`, `.cts`, `.tsx`, `.js`, `.mjs`, `.cjs`, `.jsx` |

## Use

It needs Git, Python 3.14 or newer, and for each language that you read: Rust 1.88 or newer with cargo, Go 1.26 or newer, Node 22 or newer with pnpm. The first run builds the reader into `.build/` and may download the pinned packages.

```sh
python3.14 -I tools/engine-oracle/engine_oracle.py <language> <folder>            # functions
python3.14 -I tools/engine-oracle/engine_oracle.py <language> <folder> --facts    # imports, calls, literals, types
python3.14 -I tools/engine-oracle/engine_oracle.py <language> <folder> --count    # only the totals; also with --facts
python3.14 -B -m unittest discover -s tools/engine-oracle                         # its tests
```

An older Python would refuse new syntax, so the tool stops instead of reading with it. Exit codes: 0 read, 1 a reader failed, 2 wrong use, 4 a tool is missing or its build failed. A file that the parser refuses does not change the exit code.

## The form

UTF-8 text, one JSON object per line, with `kind` in each. Every field is always there: an empty text or 0 means "none". Compare the parsed values, not the bytes, because the four languages escape texts differently.

| `kind` | Fields |
| --- | --- |
| `reader` | first line: `language`, `parser` with its version, `mode`, `listed_by` (`git` or `walk`) |
| `file` | one for each file, before its other lines: `path`, `status` (`read`, `refused`, `skipped`), `line` and `reason` when not read, `utf8` (false: some bytes are not UTF-8) |
| `gap` | `path`, `line`: Rust syntax that `syn` keeps as raw tokens. Nothing inside it is reported |
| `function` | see below |
| `import`, `call`, `literal`, `type` | see [facts](#facts) |
| `end` | last line: `files`, the number of `file` lines. Without it the output was cut |

- The files are those that Git tracks or would add. Without Git, all files are listed, in the order of their path bytes. No folder is left out by its name.
- `refused`: the parser reports an error in the file. `skipped`: no regular file, or a path that is not UTF-8. Such a file has no other line.
- Lines count from 1. Only a line feed ends a line, so CR LF is one end and a lone CR is none.

### Functions

```json
{"kind":"function","path":"src/a.rs","first":3,"last":9,"role":"function","name":"add","owner":"Table","decisions":2,"depth":1,"ifs":2,"loops":0,"endless":0,"switches":0,"arms":0,"defaults":0,"ternaries":0,"handlers":0,"list_loops":0,"list_filters":0,"ands":1,"ors":0,"coalesces":0}
```

**What is a function.** Code with parameters and a body of its own. A declaration without a body is none: trait methods without a default, overloads, abstract and ambient functions, Go functions written in assembly. A Python stub with `...` as its body has a body.

| | `role` `function` | `role` `closure` |
| --- | --- | --- |
| Rust | each `fn` with a block | each closure |
| Go | each `func` declaration with a block | each function literal |
| Python | `def`, `async def` | `lambda` |
| TypeScript | function declaration, method, accessor, constructor, also in an object literal | arrow function, function expression |

No other block is a function: Rust `async`, `const` and `try` blocks, class bodies, static blocks, comprehensions.

**`first`** is the line of this token, **`last`** the line of the last token of the body. Attributes, decorators, comments, `pub`, `export`, `static` and other words before the token do not count.

| | Token of `first` |
| --- | --- |
| Rust | `fn`; for a closure its first token, such as `move` or the first bar |
| Go | `func` |
| Python | `async` or `def`; `lambda` |
| TypeScript | `function`; the name of a method or accessor; `constructor`; the first token of an arrow function |

**`name`** is the name alone, as written, with `r#` or `#` if it has one. Quoted and computed names keep their quotes and brackets. Python names are in the form NFKC, as the language compares them. A closure has the name "", except in TypeScript, where the language names it: its own name, else the name of the variable, property, class field or assigned member (`b` in `a.b = () => 1`, `"b"` in `a["b"] = () => 1`) whose whole value it is. Round brackets or a call around the closure end that rule. A function without a name (`export default function () {}`) has "".

**`owner`** is the nearest thing around it that has a name: a function, class, Rust `impl` or `trait`. For an `impl` it is the last name in the path of the type, through `&`, `*` and round brackets, else "". For a Go method it is the type of the receiver. Modules, namespaces, object literals, interfaces and closures without a name are passed over. The owner "" means the file.

**Order**: by the place of the `first` token, so an outer function comes before its inner ones.

**Where something belongs.** Each `if`, operator and so on belongs to the innermost function whose span, from the `first` token to the last one, holds it. It is never counted twice. So a default value of a parameter belongs to the function itself, a decorator to the code around it, and a class body inside a function to that function. What stands outside every function is not reported.

### Decisions

`decisions` = `ifs` + `loops` + `ternaries` + `list_loops` + `list_filters` + the sum of (ways - 1) over all switches. So v(G) is `decisions` + 1. The strict variant adds `ands` and `ors`.

| Field | Counts |
| --- | --- |
| `ifs` | each `if`, `else if`, `elif`; Rust `if let` and `let ... else` |
| `loops` | each loop with a condition or a list: `for`, `while`, `do`, Rust `while let` |
| `endless` | loops without one: Rust `loop`, Go `for {}` and `for i := 0; ; i++ {}`, `for (;;)`. No decision. `while true` is in `loops` |
| `switches` | `match`, `switch`, type switch, `select` |
| `arms` | all arms, the default among them. `case 1: case 2:` are two arms, `case 1, 2:` and `1 \| 2 =>` are one |
| `defaults` | `default`; Rust `_`; Python `_` or a bare name, also as the last choice of an or-pattern or before `as`. With a guard an arm is no default |
| `ternaries` | `a ? b : c`, Python `b if a else c` |
| `handlers` | `except`, `catch`. No decision |
| `list_loops`, `list_filters` | each `for` and each `if` of a Python comprehension |
| `ands`, `ors` | each written `&&`, `\|\|`, `and`, `or`, also `&&=` and `\|\|=`. No decision |
| `coalesces` | `??` and `??=`. No decision |

**Ways of a switch**: its arms, and one more if it has no default and a value that fits no arm passes by. That is so in Go `switch`, TypeScript and Python. Rust `match` must cover everything and Go `select` waits, so they get no extra way. A switch without arms has one way.

Not counted: `?`, `?.`, `assert`, a guard of an arm, `else`, `finally`, chained comparison, `goto`, a conditional type, and `if` in Go templates or macros.

**`depth`** is the largest number of open control blocks of this function at any place. An `if`, a loop, a switch and a `try` each open one, for all of their parts: condition, arms, `else`, handlers, `finally`. A chain of `else if` or `elif` is one block, but `else { if }` and Python `else:` with an `if` below it are two. `let ... else` opens one. An inner function starts again at 0. `with`, `unsafe`, `async`, plain blocks, ternaries and comprehensions open none.

**Rust macros.** `syn` sees only tokens inside `name!(...)` and `macro_rules!`. Functions, decisions and calls in there are not reported. A reader that goes further must keep such finds apart.

### Facts

| `kind` | Fields |
| --- | --- |
| `import` | `path`, `line` of its keyword, `form`, `module`, `name`, `alias`, `level`, `type_only`. One line for each imported name |
| `call` | `path`, `line`, `form`, `callee`, `args` |
| `literal` | `path`, `line` of its start, `form`, `text` as written |
| `type` | `path`, `line` of its name, `form`, `name`. Declared types only |

Their order inside one file has no meaning.

**Imports**

| | `form` | `module` | `name` |
| --- | --- | --- | --- |
| Rust | `use`, `extern`, `mod` (a `mod x;` without a body) | the path before the last name, with a leading `::` if written | the last name, `self` or `*` |
| Go | `import`; `line` is that of the path or its alias | the path | "" |
| Python | `import` | the dotted name | "" |
| Python | `from`; `level` counts the dots | without the dots | the name or `*` |
| TypeScript | `import`, `export` (with `from`), `require`, `dynamic` (`import("m")`), `type` (`import("m").T`) | the path | the name, `default`, `*`, or "" for the module |

`require` and `dynamic` need one plain text as the first argument. They are calls as well. `type_only` is true for `import type`, `export type`, a name with `type`, and the form `type`.

**Calls.** `callee` holds the names of a chain, joined by `.`, or by `::` in a Rust path. Round brackets around a part, type arguments, `?.` and `!` are left out. One exception: Go `f[int](x)` gives `?`, because the text looks the same as the call of an element, `a[i](x)`. With two or more type arguments the name stays. A chain that starts at anything else than a name starts with `?`: `f().g()` gives `?.g` and `f`, `a[0]()` gives `?`, `<T as A>::f()` gives `?::f`. `line` is the line of the last name, or the one where the callee ends if it has none. `args` counts the written arguments; it is 0 for `macro` and `tag`.

| `form` | |
| --- | --- |
| `call` | all others, also Go conversions, Rust `Some(x)` and Python classes, because the text does not tell them apart. A JSX element is no call |
| `new` | TypeScript `new T` |
| `tag` | a tagged template |
| `macro` | Rust `name!(...)`, without `macro_rules!` |

**Literals.** `form` is `text`, `number`, `char` (Rust, Go), `template` (TypeScript with `${}`, Python f-strings and t-strings) or `regex`. A template is one literal, and the literals inside its holes are listed too. Adjacent Python texts are one literal each. A sign is never part of a number: `-5` gives `5`. The text keeps the line ends of the source. Included are docstrings, quoted property names, literal types, Go tags and the tokens in Rust macros. Left out are booleans, null, Rust attributes and comments, JSX text, and the paths in import and export declarations and import types. The texts in `with { type: "json" }` are listed.

**Types.** `form` is `struct`, `enum`, `union`, `trait`, `interface`, `class`, `alias`, or `defined` (Go `type A int`). A class expression has a name by the rule for closures; without one it is left out. A Rust trait alias is a `trait`. Left out are the types inside a Rust trait or `impl` and in `extern` blocks, because they are part of another item or have no form of their own.

## What it was tried on

The 12 projects of X1, read on 2026-12-26 with Go 1.27.5 and Python 3.14.11. A reader of the engine is compared at these commits. The refused files are listed in the output; all but one are test data that is wrong on purpose or uses syntax that the parser does not know. The exception is `minicore.rs` of rust-analyzer.

| Project | Commit | Read | Refused | Functions | Of them closures | Decisions |
| --- | --- | --- | --- | --- | --- | --- |
| tokio-rs/tokio | `1aa0232aa3d476e65c2de473a59912fdce2a6b83` | 824 | 0 | 10,307 | 2,181 | 3,709 |
| rust-lang/rust-analyzer | `7a25ec2e3a7927483fe7a61937c6dbc4c47ed87c` | 1,258 | 263 | 33,381 | 9,211 | 26,019 |
| zed-industries/zed | `51241d4560e98778bbf56a645655652b45993e96` | 1,789 | 0 | 135,976 | 85,006 | 64,215 |
| gohugoio/hugo | `6db7f67a95e7fe431df9c2b83e88aa4befdd832e` | 966 | 0 | 11,776 | 2,853 | 18,960 |
| hashicorp/terraform | `ff79b3b490ca06ec4acc0003212f46a0e89c9008` | 2,095 | 0 | 24,779 | 6,134 | 45,917 |
| kubernetes/kubernetes | `d699581abc147214438abca70a5b5f06bd57bdd1` | 18,396 | 0 | 242,956 | 59,430 | 400,305 |
| fastapi/fastapi | `242dc302c21cd1ac2577008ef1c9bd7b301eae7d` | 1,246 | 0 | 6,611 | 59 | 2,669 |
| django/django | `bb4be85f88aa6535bcebf2cf2f7ea5661d8b45b5` | 2,942 | 1 | 33,978 | 837 | 20,200 |
| home-assistant/core | `66a8bf30885450f87a92a31e261993bf5d765606` | 21,341 | 0 | 172,381 | 12,581 | 113,640 |
| vitejs/vite | `744c1c3c6a98234674b51a081467c4c17e16337f` | 1,770 | 2, and 2 links | 9,873 | 7,063 | 6,006 |
| angular/angular | `70ea353a47673476d46724308220a7db1747e77d` | 7,325 | 71 | 88,528 | 59,476 | 44,749 |
| microsoft/vscode | `99a3a61ca15f75b41260dbe238204d6b0e458549` | 16,331 | 21 | 509,059 | 333,134 | 334,516 |
