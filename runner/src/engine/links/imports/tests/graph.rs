//! What holds for all languages: each import is counted once, and a doubt stays one.

use super::world::World;
use crate::engine::answer::Reason;
use crate::engine::facts::{FactSet, SideSet};
use crate::engine::{ProjectSettings, Work, imports};
use crate::fixture::Random;

const NAMES: [&str; 6] = ["a", "b", "lib", "mod", "index", "__init__"];
const FOLDERS: [&str; 5] = ["", "src/", "src/a/", "b/", "src/a/b/"];
const LINES: [(&str, &[&str]); 4] = [
    (
        "rs",
        &[
            "crate::a::b",
            "super::b {a, b}",
            "a::b",
            "mod a;",
            "mod b {",
            "fn a",
            "std::a",
            "super {*}",
            "b {self}",
            "a {b as a}",
        ],
    ),
    (
        "py",
        &[
            "import a.b",
            "from . import a, b",
            "from ..b import *",
            "from a import b",
            "def a",
            "import os",
            "from .a import b",
        ],
    ),
    (
        "ts",
        &[
            "./a", "../b", "a", "a/b", "@/a", "node:a", "..", "", "@", "@a", "./a?b?c",
        ],
    ),
    (
        "go",
        &["m/a", "m", "fmt", "x.y/z", "m/src/a", "", "/", "m//a"],
    ),
];

fn random_world(random: &mut Random) -> World {
    let mut world = World::new();
    for _ in 0..=random.below(14) {
        let (ending, lines) = *random.pick(&LINES).unwrap();
        let (folder, name) = (random.pick(&FOLDERS).unwrap(), random.pick(&NAMES).unwrap());
        let mut own: Vec<&str> = (0..random.below(6))
            .map(|_| *random.pick(lines).unwrap())
            .collect();
        let open = own.iter().filter(|line| line.ends_with('{')).count();
        own.extend(vec!["}"; open]);
        world = world.file(&format!("{folder}{name}.{ending}"), &own);
    }
    let packages = [("a", ""), ("m", "b"), ("b", "src"), ("m", "src/a")];
    for (name, folder) in packages.into_iter().take(random.below(5) as usize) {
        world = world.package(name, folder, "src/lib.rs src/a/index.ts", "x.y b");
    }
    if random.below(3) == 0 {
        world = world.alias("", "@/*", &["src/*"]);
    }
    world
}

#[test]
fn each_import_is_in_exactly_one_list() {
    let mut random = Random::new(5);
    let mut counts = [0_usize; 3];
    for _ in 0..10_000 {
        let world = random_world(&mut random);
        let (project, graph) = world.graph();
        let mut own: Vec<_> = graph
            .edges
            .iter()
            .map(|edge| (edge.from, edge.import))
            .collect();
        assert!(graph.edges.is_sorted() && graph.outside.is_sorted());
        own.dedup();
        let all: usize = project
            .records()
            .iter()
            .map(|record| record.imports.len())
            .sum();
        assert_eq!(
            own.len() + graph.outside.len() + graph.unresolved.len(),
            all
        );
        let outside = graph
            .outside
            .iter()
            .map(|import| (import.from, import.import));
        assert!(
            outside
                .into_iter()
                .all(|import| own.binary_search(&import).is_err())
        );
        assert!(
            graph
                .edges
                .iter()
                .all(|edge| project.sources().file(edge.to).is_some())
        );
        let sums = [own.len(), graph.outside.len(), graph.unresolved.len()];
        counts
            .iter_mut()
            .zip(sums)
            .for_each(|(count, sum)| *count += sum);
    }
    assert!(counts.iter().all(|&count| count > 5_000), "{counts:?}");
}

#[test]
fn an_unread_manifest_never_makes_an_import_certain() {
    let mut random = Random::new(6);
    for _ in 0..3_000 {
        let world = random_world(&mut random);
        let (_, whole) = world.graph();
        let (_, open) = world.gap().graph();
        assert_eq!(open.edges, whole.edges);
        assert!(open.outside.iter().all(|own| whole.outside.contains(own)));
        assert!(open.unresolved.len() >= whole.unresolved.len());
    }
}

#[test]
fn an_unread_file_is_a_target_when_it_stands_on_this_side() {
    let world = World::new().file("a.ts", &["./b", "./c"]);
    let world = world
        .unread("b.ts", SideSet::HEAD)
        .unread("c.ts", SideSet::base(0));
    assert_eq!(world.found("a.ts"), ["b.ts", "?"]);
    // All records stand on both sides here, so nobody knows on which one `c` is missing.
    let mut both = world;
    let sides = SideSet::HEAD.with(SideSet::base(0));
    for path in ["a.ts", "b.ts"] {
        both.files.get_mut(path).unwrap().2 = sides;
    }
    assert_eq!(both.found("a.ts"), ["b.ts", "?"]);
}

#[test]
fn settings_that_nobody_filled_leave_names_open() {
    let mut world = World::new()
        .file("a.py", &["import b", "import c"])
        .files(&["b.py"]);
    world.settings = ProjectSettings::default();
    assert_eq!(world.found("a.py"), ["b.py", "?"]);
}

#[test]
fn twice_the_project_costs_twice_the_steps() {
    let spent = |count: u32| {
        let mut world = World::new();
        for number in 0..count {
            let next = (number + 1) % count;
            world = world
                .file(
                    &format!("r/src/m{number}.rs"),
                    &[&format!("crate::m{next}::X"), "std::fmt"],
                )
                .file(&format!("p/m{number}.py"), &[&format!("import m{next}")])
                .file(
                    &format!("t/m{number}.ts"),
                    &[&format!("./m{next}"), "react"],
                )
                .file(&format!("g/m{number}/a.go"), &[&format!("x.y/g/m{next}")]);
        }
        let world = world
            .file("r/src/lib.rs", &[])
            .package("r", "r", "r/src/lib.rs", "")
            .package("x.y/g", "g", "", "");
        let (project, work) = (
            world.project(),
            Work::new(u64::MAX, None, FactSet::default()),
        );
        let graph = imports(&project, &world.settings, &work).unwrap();
        assert_eq!(
            (graph.edges.len(), graph.unresolved.len()),
            (count as usize * 4, 0)
        );
        work.spent()
    };
    let (once, twice) = (spent(500), spent(1_000));
    assert!(twice * 10 <= once * 22, "{once} {twice}");
}

#[test]
fn a_package_of_many_files_cannot_fill_the_memory() {
    let mut world = World::new();
    for number in 0..400 {
        let import = ["m/big"; 20];
        world = world
            .file(&format!("big/a{number}.go"), &[])
            .file(&format!("user/a{number}.go"), &import);
    }
    let world = world.package("m", "", "", "");
    let project = world.project();
    let limit = project
        .records()
        .iter()
        .map(|record| u64::from(record.tokens))
        .sum::<u64>();
    let work = Work::new(limit * 40 + 100_000, None, FactSet::default());
    let graph = imports(&project, &world.settings, &work);
    assert_eq!(graph.map(|graph| graph.edges.len()), Err(Reason::WorkLimit));
}
