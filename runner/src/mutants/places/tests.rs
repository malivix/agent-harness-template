//! Which places are found, and which are left alone.

use super::*;

fn all(language: SourceLanguage, text: &str) -> Vec<Place> {
    find(language, text.as_bytes(), &|_| true).unwrap()
}

/// `line: was -> now` for each place.
fn said(language: SourceLanguage, text: &str) -> Vec<String> {
    let line = |own: &Place| {
        let was = match own.kind {
            MutantKind::Emptied => own.function.as_str(),
            MutantKind::LeftOutCall
            | MutantKind::TurnedCondition
            | MutantKind::AndOr
            | MutantKind::Edge => own.was.as_str(),
        };
        format!("{}: {was} -> {}", own.line, own.now)
    };
    all(language, text).iter().map(line).collect()
}

/// Only the kinds beside emptied functions.
fn lines(language: SourceLanguage, text: &str) -> Vec<String> {
    let kept: Vec<Place> = all(language, text);
    let kept = kept.iter().filter(|own| own.kind != MutantKind::Emptied);
    kept.map(|own| format!("{} -> {}", own.was, own.now))
        .collect()
}

#[test]
fn rust_has_each_kind() {
    let text = "
fn a(x: usize, on: bool) -> bool {
    if on {
        save(x)?;
    }
    if x < limit(3) && on || x == 7 {
        y.push(1);
    }
    x > 2
        || on
}
";
    assert_eq!(
        said(SourceLanguage::Rust, text),
        [
            "2: a -> true",
            "2: a -> false",
            "3: on -> !on",
            "4: save(x)? -> ",
            "6: x < limit(3) && on -> x < limit(3) || on",
            "7: y.push(1) -> ",
            "9: x > 2 -> x >= 2",
            "10: x > 2 || on -> x > 2 && on",
        ]
    );
}

#[test]
fn python_has_each_kind() {
    let text = "
def a(x, on):
    \"\"\"Says it.\"\"\"
    if on:
        save(x)
    elif x < 3:
        y.push(1)
    return x == 2 and on
";
    assert_eq!(
        said(SourceLanguage::Python, text),
        [
            "2: a -> None",
            "4: on -> not on",
            "5: save(x) -> ",
            "6: x < 3 -> x <= 3",
            "7: y.push(1) -> ",
            "8: x == 2 and on -> x == 2 or on",
        ]
    );
}

#[test]
fn go_has_each_kind() {
    let text = "package a

func a(x int, on bool) (int, error) {
	if err := check(x); on {
		save(x)
	}
	for i := 0; i < x; i++ {
		y.Push(1)
	}
	return x, nil
}
";
    assert_eq!(
        said(SourceLanguage::Go, text),
        [
            "3: a -> zero values",
            "4: on -> !on",
            "5: save(x) -> ",
            "7: i < x -> i <= x",
            "8: y.Push(1) -> ",
        ]
    );
}

#[test]
fn what_changes_nothing_a_test_checks_is_left_alone() {
    let rust = "
fn a(x: usize) {
    list.reserve(x < 3);
    log::info(x < 3);
    println!(\"{}\", x < 3);
    assert_eq!(x < 3, true);
    assert_small(x);
    const SMALL: bool = 1 < 3;
    list.sort_by(|a, b| a < b);
    let y: Vec<u8> = f::<Vec<u8>>();
    if cfg!(test) {}
    if let Some(y) = x && on {}
    drop(x);
}
#[cfg(test)]
fn b(x: usize) -> bool { x < 3 }
const fn c(x: usize) -> bool { x < 3 }
impl fmt::Display for A { fn fmt(&self) -> usize { self.0 } }
fn d() -> Option<u8> { None }
fn e() {}
fn f() { println!(\"x\"); }
";
    // A sort that is missing is worth a test, and its comparison is not.
    let left = lines(SourceLanguage::Rust, rust);
    assert_eq!(left, ["list.sort_by(|a, b| a < b) -> "]);
    let emptied: Vec<String> = all(SourceLanguage::Rust, rust)
        .iter()
        .filter(|own| own.kind == MutantKind::Emptied)
        .map(|own| own.function.clone())
        .collect();
    assert_eq!(emptied, ["a"]);
    let python = "
A = 1 < 2
def a(x):
    logger.info(x < 3)
    print(x)
    y = f\"{x < 3}\"
    z = 1 < x < 3
    if x is None:
        pass
    handle.close()
def b() -> None:
    pass
class C:
    B = 1 < 2
    def __repr__(self):
        return self.x == 1
";
    assert_eq!(
        lines(SourceLanguage::Python, python),
        ["self.x == 1 -> self.x != 1"]
    );
    let go = "package a
func Less(i, j int) bool { return i < j }
func a() {
	sort.Slice(x, func(i, j int) bool { return x[i] < x[j] })
	fmt.Println(1 < y)
	b.Grow(3)
	x := []Pair[int]{}
}
";
    let sort = "sort.Slice(x, func(i, j int) bool { return x[i] < x[j] }) -> ";
    assert_eq!(lines(SourceLanguage::Go, go), [sort]);
}

#[test]
fn the_edge_of_a_length_is_turned_round_instead() {
    let rust = "fn a() -> A { b(x.len() > 0, 0 < x.len(), y > 0) }";
    // One place for each line.
    assert_eq!(
        lines(SourceLanguage::Rust, rust),
        ["x.len() > 0 -> x.len() == 0"]
    );
    let python = "def a(x):\n    return b(\n        len(x) > 0,\n        x > 0,\n    )\n";
    assert_eq!(
        lines(SourceLanguage::Python, python),
        ["len(x) > 0 -> len(x) == 0", "x > 0 -> x >= 0"]
    );
}

#[test]
fn operands_end_where_the_language_ends_them() {
    let one = |text: &str| {
        let text = format!("fn a() -> A {{\n    {text}\n}}\n");
        lines(SourceLanguage::Rust, &text).join("; ")
    };
    assert_eq!(one("x.iter().any(|y| y < 3)"), "y < 3 -> y <= 3");
    assert_eq!(one("let z = a | b == c;"), "a | b == c -> a | b != c");
    assert_eq!(
        one("let z = !(a < b as u8 + 1);"),
        "a < b as u8 + 1 -> a <= b as u8 + 1"
    );
    assert_eq!(
        one("let z = f(a, b.c() < d[1], e);"),
        "b.c() < d[1] -> b.c() <= d[1]"
    );
    assert_eq!(one("A { b: c < d, e }"), "c < d -> c <= d");
    assert_eq!(one("while a < b {}"), "a < b -> a <= b");
    assert_eq!(
        one("match x { y if y < 3 => 1, _ => 2 }"),
        "y < 3 -> y <= 3"
    );
    // A value with braces behind it is left alone, and so is a block before it.
    assert_eq!(one("let z = a == B { c: 1 };"), "");
    assert_eq!(one("return a && b && c;"), "a && b -> a || b");
}

#[test]
fn only_wanted_lines_get_a_place() {
    let text = "fn a(x: u8) -> bool {\n    let y = x < 3;\n    let z = x < 4;\n    b(y, z)\n}\n";
    let own = find(SourceLanguage::Rust, text.as_bytes(), &|line| line == 3).unwrap();
    let own: Vec<u32> = own.iter().map(|own| own.line).collect();
    assert_eq!(own, [3], "one edited line does not empty the function");
}

#[test]
fn a_function_without_a_simple_value_says_so() {
    let text = "fn a() -> Tree { grow(1) }\nfn b() -> io::Result<Vec<(u8, u8)>> { c() }\n";
    let own = all(SourceLanguage::Rust, text);
    let own: Vec<_> = own
        .iter()
        .map(|own| (own.function.as_str(), own.now.as_str(), own.edit.is_ok()))
        .collect();
    assert_eq!(own, [("a", "", false), ("b", "Ok(Vec::new())", true)]);
}

#[test]
fn a_test_is_new_when_its_head_is() {
    let text = "#[test]\nfn old() {}\n#[test]\nfn young() {}\n";
    let own = tests_on(SourceLanguage::Rust, text.as_bytes(), &|line| line == 4);
    assert_eq!(own.unwrap(), ["young"]);
}

#[test]
fn the_advice_asks_for_an_effect_where_nothing_is_returned() {
    let text = "
fn save(x: usize) {
    keep(x);
}
fn load(x: usize) -> bool {
    has(x)
}
";
    let all = all(SourceLanguage::Rust, text);
    let emptied = all.iter().filter(|own| own.kind == MutantKind::Emptied);
    let advice: Vec<&str> = emptied.map(|own| own.advice.as_str()).collect();
    assert_eq!(
        advice,
        [
            "write a test that checks what `save` does",
            // One for `true` and one for `false`.
            "write a test that checks what `load` returns",
            "write a test that checks what `load` returns",
        ]
    );
}

/// Where both sides are equal, each way gives the same value.
#[test]
fn the_edge_of_a_plain_choice_is_left_alone() {
    let none = |language, text: &str| assert_eq!(lines(language, text), [""; 0], "{text}");
    for body in [
        "for i := range all {\n\t\titem := all[i]\n\t\tif item < low {\n\t\t\tlow = item\n\t\t}\n\t}\n\treturn low",
        "if v < low {\n\t\treturn low\n\t} else if v > high {\n\t\treturn high\n\t}\n\treturn v",
        "if v < low {\n\t\treturn low\n\t}\n\tif v > high {\n\t\treturn high\n\t}\n\treturn v",
        "if v > all[0] {\n\t\treturn v\n\t}\n\treturn all[0]",
    ] {
        none(
            SourceLanguage::Go,
            &format!("package a\n\nfunc a(v int) int {{\n\t{body}\n}}\n"),
        );
    }
    none(
        SourceLanguage::Rust,
        "fn a(x: u8, y: u8) -> u8 { if x < y { x } else { y } }",
    );
    none(
        SourceLanguage::Rust,
        "fn a(x: u8, y: u8) -> u8 { if x < y { return x; } y }",
    );
    none(
        SourceLanguage::Rust,
        "fn a(&mut self, y: u8) { if y > self.top { self.top = y; } }",
    );
    none(
        SourceLanguage::Python,
        "def a(x, y):\n    if x < y:\n        x = y\n    return x\n",
    );
    none(
        SourceLanguage::Python,
        "def a(x, y):\n    if x < y:\n        return x\n    else:\n        return y\n",
    );
    none(
        SourceLanguage::Python,
        "def a(x, y):\n    return x if x < y else y\n",
    );
    none(
        SourceLanguage::TypeScript,
        "function a(x: number, y: number) {\n  if (x < y) {\n    return y;\n  }\n  return x;\n}\n",
    );
}

/// The same forms with one thing more, which a test can see.
#[test]
fn a_choice_that_does_more_keeps_its_edge() {
    let one = |language, text: &str| assert_eq!(lines(language, text).len(), 1, "{text}");
    for body in [
        "if item > top {\n\t\ttop = item\n\t\tat = 3\n\t}\n\treturn at",
        "if v < low {\n\t\treturn low\n\t}\n\treturn 0",
        "if v < low {\n\t\ttop = low\n\t}\n\treturn top",
        "if v < low {\n\t\tlow = v\n\t} else {\n\t\tat = 3\n\t}\n\treturn at",
    ] {
        one(
            SourceLanguage::Go,
            &format!("package a\n\nfunc a(v int) int {{\n\t{body}\n}}\n"),
        );
    }
    one(
        SourceLanguage::Rust,
        "fn a(x: A, y: A) -> A { if x.k < y.k { x } else { y } }",
    );
    one(
        SourceLanguage::Rust,
        "fn a(x: u8, y: u8) -> u8 { if x < y { b.x } else { b.y } }",
    );
    one(
        SourceLanguage::Rust,
        "fn a(x: u8, y: u8) -> u8 { if x == y { x } else { y } }",
    );
    one(
        SourceLanguage::Python,
        "def a(x, y):\n    return x if x < y else y + 1\n",
    );
    one(
        SourceLanguage::Python,
        "def a(x, y):\n    return x if x < y else 0\n",
    );
}
