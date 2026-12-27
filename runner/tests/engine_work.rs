//! The speed guard of the measure engine (experiment X9). It counts work and reads no clock, so it
//! says the same on a slow machine and on a busy one.
//!
//! Each input is made at a size, at twice and at four times that size. Twice the input may cost at
//! most 2.2 times the work, and each step has a fixed limit for its size. A step that nobody
//! counts is not seen here: whoever looks at bytes, tokens or names without moving must draw for
//! it, as the types `Fuel` and `Work` say.
//!
//! Git starts have their own test beside the code, `a_run_with_one_base_starts_git_eight_times`.
//!
//! It only reports, so a plain test run leaves it out: the rule of X9 asked for 6 of 6 planted slow
//! spots, and it missed one in each of two sets. Run it after a change to a reader or a join, with
//! `cargo test --locked --offline --test engine_work -- --ignored`.

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::path::Path;
    use std::sync::Arc;

    use harness_runner::engine::answer::Reason;
    use harness_runner::engine::facts::{
        ByteOrigin, Change, FactGroup, FactSet, FileLook, PathClass, SideSet, SourceFile,
        SourceLanguage, SourceSet, TokenKind, Tokens,
    };
    use harness_runner::engine::{
        ByteSource, Fuel, Graph, Limits, ProjectSettings, ReadPlan, Reading, Work, imports, read,
        tokens,
    };

    const IMPORTS: FactSet = FactSet::of(&[FactGroup::Imports]);

    /// What a step may add whatever the size of the input is.
    const START: u64 = 1_000;

    /// Files in memory. The path of each one is its number.
    #[derive(Debug)]
    struct Memory(Vec<String>);

    impl ByteSource for Memory {
        fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
            let number = file.path.file_stem().and_then(|stem| stem.to_str());
            let number: usize = number.unwrap().trim_start_matches('m').parse().unwrap();
            into.clear();
            into.extend_from_slice(self.0[number].as_bytes());
            Ok(())
        }
    }

    /// Reads the texts as the engine does. One thread, so no work depends on who was faster.
    fn read_all(ending: &str, texts: Vec<String>) -> Reading {
        let files = texts.iter().enumerate().map(|(number, text)| {
            // As many digits for each, so the files are sorted as the engine wants them.
            let path = format!("m{number:05}.{ending}");
            SourceFile {
                language: SourceLanguage::of(Path::new(&path)),
                path: Arc::from(Path::new(&path)),
                class: PathClass::Product,
                new_class: None,
                hidden: false,
                side: SideSet::HEAD,
                origin: ByteOrigin::Disk,
                size: text.len() as u64,
                look: FileLook::Unknown,
            }
        });
        let set = SourceSet {
            root: "".into(),
            files: files.collect(),
            gaps: Vec::new(),
            modules: Vec::new(),
            change: Change {
                head: None,
                bases: Ok(Vec::new()),
                files: Vec::new(),
                commits: Vec::new(),
            },
        };
        let plan = ReadPlan {
            units: &[],
            needs: IMPORTS,
            settings: Vec::new(),
        };
        let limits = Limits {
            threads: 1,
            ..Limits::gate()
        };
        read(&Arc::new(set), &Memory(texts), plan, &limits).unwrap()
    }

    /// A text that grows: `head`, then `open` many times, `middle`, `close` as often, and `tail`.
    struct Form {
        ending: &'static str,
        head: &'static str,
        open: &'static str,
        middle: &'static str,
        close: &'static str,
        tail: &'static str,
    }

    impl Form {
        fn text(&self, times: usize) -> String {
            let (open, close) = (self.open.repeat(times), self.close.repeat(times));
            [self.head, &open, self.middle, &close, self.tail].concat()
        }
    }

    const fn flat(ending: &'static str, piece: &'static str) -> Form {
        nested(ending, "", [piece, "", ""], "")
    }

    const fn nested(
        ending: &'static str,
        head: &'static str,
        [open, middle, close]: [&'static str; 3],
        tail: &'static str,
    ) -> Form {
        Form {
            ending,
            head,
            open,
            middle,
            close,
            tail,
        }
    }

    /// What lies one behind the other.
    const FLAT: &[Form] = &[
        // Comments, closed and not.
        flat("rs", "/* a */ // b\n"),
        flat("rs", "/* a "),
        flat("go", "/* a */ // b\n"),
        flat("ts", "/* a */ // b\n"),
        flat("ts", "/* a "),
        flat("py", "# a\n"),
        // Brackets and texts without an end.
        flat("rs", "{ ( [ "),
        flat("rs", ") ] } "),
        flat("go", "]"),
        flat("ts", "("),
        flat("tsx", "<"),
        flat("ts", "a = /b"),
        flat("ts", "(/["),
        flat("ts", "`"),
        flat("py", "(a\n"),
        // Brackets that close with the wrong partner.
        nested("rs", "", ["( ", "", "] "], ""),
        nested("go", "", ["( ", "", "] "], ""),
        nested("ts", "", ["( ", "", "] "], ""),
        nested("py", "", ["( ", "", "] "], ""),
        // One long line.
        nested("rs", "const A: &[u8] = &[", ["1, b'a', C, ", "", ""], "];"),
        nested(
            "go",
            "package a\nvar b = []int{",
            ["1, c, 'd', ", "", ""],
            "}\n",
        ),
        nested("ts", "a = [", ["'b', c, 12, ", "", ""], "];"),
        nested("py", "a = [", ["'b', c, 12, ", "", ""], "]\n"),
        // One name again and again.
        flat("rs", "fn total() { total = total + total; }\n"),
        flat("go", "func total() { total = total + total }\n"),
        flat("ts", "total = total + total;\n"),
        flat("py", "total = total + total\n"),
        // Equal blocks.
        flat("rs", "fn a() { if b { c(d); } else { e(f); } }\n"),
        flat("go", "func a() { if b { c(d) } else { e(f) } }\n"),
        flat("ts", "function a() { if (b) { c(d); } else { e(f); } }\n"),
        flat("py", "def a():\n if b:\n  c(d)\n else:\n  e(f)\n"),
        // A table of equal items.
        nested(
            "rs",
            "const A: &[B] = &[\n",
            ["B { c: 1, d: \"e\" },\n", "", ""],
            "];",
        ),
        nested(
            "go",
            "package a\nvar b = []C{\n",
            ["{D: 1, E: \"f\"},\n", "", ""],
            "}\n",
        ),
        nested("ts", "a = [\n", ["{ b: 1, c: 'd' },\n", "", ""], "];"),
        nested("py", "a = [\n", ["{'b': 1, 'c': 'd'},\n", "", ""], "]\n"),
        // One `if` after the other with a read in each.
        nested("rs", "fn f(a: A) {\n", ["if a.b { c(a); }\n", "", ""], "}"),
        nested(
            "go",
            "package a\nfunc f(a A) {\n",
            ["if a.b { c(a) }\n", "", ""],
            "}\n",
        ),
        nested(
            "ts",
            "function f(a) {\n",
            ["if (a.b) { c(a); }\n", "", ""],
            "}",
        ),
        nested("py", "def f(a):\n", [" if a.b: c(a)\n", "", ""], ""),
        // Chains.
        nested(
            "rs",
            "fn f() { if a { } ",
            ["else if a { b } ", "", ""],
            "}",
        ),
        nested(
            "go",
            "package a\nfunc f() { if a { } ",
            ["else if a { b() } ", "", ""],
            "}\n",
        ),
        nested("ts", "if (a) {} ", ["else if (a) { b } ", "", ""], ""),
        nested("py", "if a: b\n", ["elif a: b\n", "", ""], ""),
        nested("ts", "a = ", ["b ? c : ", "", ""], "d;"),
        nested("py", "a = ", ["b if c else ", "", ""], "d\n"),
        nested("rs", "fn f() { ", ["if break {} ", "", ""], "}"),
    ];

    /// What lies inside each other. Deeper than 256 levels no file is read, so these grow to a
    /// depth and then in number.
    const NESTED: &[Form] = &[
        nested("ts", "a = ", ["`b${", "c", "}`"], ";\n"),
        nested("js", "a = ", ["`${", "c", "} b`"], ";\n"),
        nested("py", "a = ", ["f'b{", "c", "}'"], "\n"),
        nested("rs", "const A: B = ", ["(", "c", ")"], ";\n"),
        nested("go", "var a = ", ["(", "c", ")"], "\n"),
        nested("ts", "a = ", ["f([", "c", "])"], ";\n"),
        nested("py", "a = ", ["(", "c", ")"], "\n"),
        nested("rs", "fn f() { ", ["if a { ", "b", " }"], " }\n"),
        nested("tsx", "a = ", ["<b>", "c", "</b>"], ";\n"),
    ];

    /// The work for one text, and its limits.
    fn cost(form: &Form, text: String) -> [u64; 2] {
        let start: String = text.chars().take(60).collect();
        let reading = read_all(form.ending, vec![text]);
        assert_eq!(reading.gaps.files, [], "not read: {start}");
        let counts = reading.counts;
        let (lexer, tree) = (counts.lexer_steps, counts.tree_steps);
        assert!(lexer > 0, "nothing was counted: {start}");
        // Three looks at each byte, and one step to write each token.
        let most = counts.bytes * 3 + counts.tokens + START;
        assert!(lexer <= most, "{lexer} for bytes: {start}");
        assert!(
            tree <= counts.tokens * 16 + START,
            "{tree} for tokens: {start}"
        );
        [lexer, tree]
    }

    /// Fails when a step grows faster than the input. `costs` are those of the size, of twice and
    /// of four times that size.
    fn assert_linear<const N: usize>(costs: [[u64; N]; 3], what: &str) {
        for pair in costs.windows(2) {
            for (once, twice) in pair[0].iter().zip(pair[1]) {
                assert!(twice * 10 <= once * 22, "{costs:?}: {what}");
            }
        }
    }

    #[test]
    #[ignore = "it only reports, see X9; run with --ignored"]
    fn twice_the_text_costs_at_most_2_2_times_the_work() {
        for form in FLAT {
            let costs = [500, 1_000, 2_000].map(|times| cost(form, form.text(times)));
            assert_linear(costs, form.open);
        }
    }

    #[test]
    #[ignore = "it only reports, see X9; run with --ignored"]
    fn deeper_nesting_costs_no_more_than_longer_text() {
        for form in NESTED {
            let deeper = [30, 60, 120].map(|depth| cost(form, form.text(depth)));
            assert_linear(deeper, form.open);
            let more = [10, 20, 40].map(|times| cost(form, form.text(40).repeat(times)));
            assert_linear(more, form.open);
        }
    }

    /// Text with a name of its own in each line, and one that all lines have.
    fn names(count: usize) -> String {
        let mut text = String::new();
        for number in 0..count {
            writeln!(text, "own_{number} = common + common").unwrap();
        }
        text
    }

    /// The hash starts at random, so the limit has to hold for each start.
    #[test]
    #[ignore = "it only reports, see X9; run with --ignored"]
    fn a_name_costs_two_and_a_half_looks() {
        let costs = [2_000, 4_000, 8_000].map(|count| {
            let text = names(count);
            let mut list = Tokens::default();
            let mut fuel = Fuel::for_text(text.len());
            tokens(
                SourceLanguage::Python,
                text.as_bytes(),
                &mut fuel,
                &mut list,
            )
            .unwrap();
            let is_name = |kind: &&TokenKind| **kind == TokenKind::Name;
            let all = list.kind.iter().filter(is_name).count() as u64;
            let looks = read_all("py", vec![text]).counts.name_steps;
            assert!(looks > 0 && looks * 10 <= all * 25, "{looks} for {all}");
            [looks]
        });
        assert_linear(costs, "names");
    }

    /// What it costs to find the files behind the imports of `texts`, which are at least `edges`.
    fn joining(ending: &str, texts: Vec<String>, edges: usize) -> [u64; 1] {
        let reading = read_all(ending, texts);
        let work = Work::new(u64::MAX, None, IMPORTS);
        let found = imports(&reading.head, &ProjectSettings::default(), &work).unwrap();
        assert!(found.edges.len() >= edges, "{} edges", found.edges.len());
        [work.spent()]
    }

    #[test]
    #[ignore = "it only reports, see X9; run with --ignored"]
    fn twice_the_files_cost_twice_the_joining() {
        let costs = [200, 400, 800].map(|count| {
            let texts = (0..count).map(|own| {
                let next = (own + 1) % count;
                format!("import m{next:05}\nfrom m{own:05} import a\nimport os, absent\n")
            });
            joining("py", texts.collect(), count)
        });
        assert_linear(costs, "Python files");
        let script = [200, 400, 800].map(|count| {
            let texts = (0..count).map(|own| {
                let next = (own + 1) % count;
                format!("import {{ a }} from './m{next:05}';\nimport b from 'absent';\n")
            });
            joining("ts", texts.collect(), count)
        });
        assert_linear(script, "TypeScript files");
    }

    #[test]
    #[ignore = "it only reports, see X9; run with --ignored"]
    fn twice_the_imports_of_a_file_cost_twice_the_joining() {
        for (ending, line) in [
            ("py", "from m00001 import a, b\n"),
            ("ts", "import { a, b } from './m00001';\n"),
        ] {
            let costs = [500, 1_000, 2_000]
                .map(|count| joining(ending, vec![line.repeat(count), String::new()], count));
            assert_linear(costs, line);
        }
    }

    /// The work of each search over one graph.
    fn searches(count: u32, edges: &[(u32, u32)]) -> [u64; 5] {
        let graph = Graph::from_edges(count, edges).unwrap();
        let spent = |search: &dyn Fn(&Work) -> Result<(), Reason>| {
            let work = Work::new(u64::MAX, None, FactSet::default());
            search(&work).unwrap();
            work.spent()
        };
        [
            spent(&|work| graph.components(work).map(drop)),
            spent(&|work| graph.reach_counts(work).map(drop)),
            spent(&|work| graph.reach_from(&[count - 1], work).map(drop)),
            spent(&|work| graph.layers(work).map(drop)),
            spent(&|work| graph.articulation(work).map(drop)),
        ]
    }

    /// Each node leads to all before it, so twice the links need only 1.4 times the nodes.
    #[test]
    #[ignore = "it only reports, see X9; run with --ignored"]
    fn twice_the_links_cost_twice_the_search() {
        let costs = [200_u32, 283, 400].map(|count| {
            let edges = (0..count).flat_map(|from| (0..from).map(move |to| (from, to)));
            searches(count, &edges.collect::<Vec<_>>())
        });
        assert_linear(costs, "dense graph");
    }

    /// Few links for each node, so a look at all nodes for each node shows. The reach is counted
    /// for 2,048 nodes at once, so it is linear only up to there.
    #[test]
    #[ignore = "it only reports, see X9; run with --ignored"]
    fn twice_the_nodes_cost_twice_the_search() {
        for step in [1, 2] {
            let costs = [500_u32, 1_000, 2_000].map(|count| {
                let edges = (step..count).map(|from| (from, from - step));
                searches(count, &edges.collect::<Vec<_>>())
            });
            assert_linear(costs, "long chain");
        }
    }
}
