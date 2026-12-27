//! The graph against plain definitions, and its limits.

use super::super::Work;
use super::super::answer::Reason;
use super::super::facts::FactSet;
use super::Graph;
use crate::fixture::Random;

type Edges = Vec<(u32, u32)>;

fn work() -> Work {
    Work::new(u64::MAX, None, FactSet::default())
}

fn graph(count: u32, edges: &[(u32, u32)]) -> Graph {
    Graph::from_edges(count, edges).unwrap()
}

/// `table[a][b]`: a way of one or more edges leads from `a` to `b`. Warshall's three loops.
fn ways(count: u32, edges: &[(u32, u32)]) -> Vec<Vec<bool>> {
    let size = count as usize;
    let mut table = vec![vec![false; size]; size];
    for &(from, to) in edges {
        if from < count && to < count {
            table[from as usize][to as usize] = true;
        }
    }
    for middle in 0..size {
        for from in 0..size {
            for to in 0..size {
                table[from][to] |= table[from][middle] && table[middle][to];
            }
        }
    }
    table
}

/// How many parts the graph has without the node `gone`, when directions do not count.
fn parts(count: u32, edges: &[(u32, u32)], gone: u32) -> usize {
    let mut label: Vec<u32> = (0..count).collect();
    for _ in 0..count {
        for &(from, to) in edges {
            if from < count && to < count && from != gone && to != gone {
                let low = label[from as usize].min(label[to as usize]);
                label[from as usize] = low;
                label[to as usize] = low;
            }
        }
    }
    let own = (0..count).filter(|&node| node != gone && label[node as usize] == node);
    own.count()
}

/// Up to 12 nodes, from no edge to nearly all, with loops, repeats and edges out of range.
fn random_edges(random: &mut Random) -> (u32, Edges) {
    let count = random.below(13);
    let most = 1 + random.below(count * count + 2);
    let edges = (0..random.below(most))
        .map(|_| (random.below(count + 1), random.below(count + 1)))
        .collect();
    (count, edges)
}

/// The longest way down over cycles as one step, straight from the definition.
fn slow_layers(ways: &[Vec<bool>]) -> Vec<u32> {
    let size = ways.len();
    let mut layers = vec![0_u32; size];
    for _ in 0..size {
        for from in 0..size {
            for to in 0..size {
                if ways[from][to] && !ways[to][from] {
                    layers[from] = layers[from].max(layers[to] + 1);
                }
                if ways[from][to] && ways[to][from] {
                    layers[from] = layers[from].max(layers[to]);
                }
            }
        }
    }
    layers
}

fn compare(count: u32, edges: &[(u32, u32)], random: &mut Random) {
    let (own, table) = (graph(count, edges), ways(count, edges));
    let size = count as usize;
    let case = format!("{count} {edges:?}");
    for node in 0..=count {
        let mut slow: Vec<u32> = edges
            .iter()
            .filter(|edge| edge.0 == node && node < count && edge.1 < count)
            .map(|edge| edge.1)
            .collect();
        slow.sort_unstable();
        slow.dedup();
        assert_eq!(own.targets(node), slow, "{case}");
    }
    let cycles = own.components(&work()).unwrap();
    assert_eq!(cycles.of.len(), size);
    let mut numbers = cycles.of.clone();
    numbers.sort_unstable();
    numbers.dedup();
    assert!(numbers.iter().copied().eq(0..cycles.count), "{case}");
    for from in 0..size {
        for to in 0..size {
            let is_same = from == to || (table[from][to] && table[to][from]);
            assert_eq!(cycles.of[from] == cycles.of[to], is_same, "{case}");
            assert!(
                !table[from][to] || cycles.of[from] >= cycles.of[to],
                "{case}"
            );
        }
    }
    let reach: Vec<u32> = (0..size)
        .map(|from| {
            (0..size)
                .filter(|&to| to != from && table[from][to])
                .count()
        })
        .map(|found| u32::try_from(found).unwrap())
        .collect();
    assert_eq!(own.reach_counts(&work()).unwrap(), reach, "{case}");
    assert_eq!(own.layers(&work()).unwrap(), slow_layers(&table), "{case}");
    let starts: Vec<u32> = (0..random.below(4))
        .map(|_| random.below(count + 2))
        .collect();
    let slow = (0..count).filter(|&to| {
        let mut inside = starts.iter().filter(|&&start| start < count);
        inside.any(|&start| start == to || table[start as usize][to as usize])
    });
    let fast = own.reach_from(&starts, &work()).unwrap();
    assert!(fast.iter().eq(slow), "{case} from {starts:?}");
    let whole = parts(count, edges, u32::MAX);
    let is_alone = |node: u32| {
        !edges.iter().any(|&(from, to)| {
            from != to && from < count && to < count && (from == node || to == node)
        })
    };
    // Without a node that stands alone there is one part less, and that is no cut.
    let cuts = (0..count).filter(|&node| !is_alone(node) && parts(count, edges, node) > whole);
    assert!(own.articulation(&work()).unwrap().iter().eq(cuts), "{case}");
}

#[test]
fn it_equals_brute_force_on_20_000_random_graphs() {
    let mut random = Random::new(19);
    for _ in 0..20_000 {
        let (count, edges) = random_edges(&mut random);
        compare(count, &edges, &mut random);
    }
}

#[test]
fn reach_over_several_blocks_equals_a_search_from_each_node() {
    let mut random = Random::new(23);
    for (count, links) in [(4_096, 5_000), (5_000, 6_000), (6_145, 12_000)] {
        let edges: Edges = (0..links)
            .map(|_| (random.below(count), random.below(count)))
            .collect();
        let own = graph(count, &edges);
        let fast = own.reach_counts(&work()).unwrap();
        for node in (0..count).step_by(7) {
            let slow = own.reach_from(&[node], &work()).unwrap().len() - 1;
            assert_eq!(u64::from(fast[node as usize]), slow, "{node} of {count}");
        }
    }
}

/// `0 -> 1 -> 2 ...`: a recursive search would need a frame for each of them.
fn chain(count: u32) -> Edges {
    (1..count).map(|node| (node - 1, node)).collect()
}

#[test]
fn a_chain_of_a_million_nodes_needs_no_stack() {
    let count = 1_000_000;
    let mut edges = chain(count);
    let long = graph(count, &edges);
    // A small stack on purpose: only loops pass here.
    let small = std::thread::Builder::new().stack_size(64 << 10);
    std::thread::scope(|scope| {
        let run = small.spawn_scoped(scope, || {
            let cycles = long.components(&work()).unwrap();
            assert_eq!((cycles.count, cycles.of[0]), (count, count - 1));
            assert_eq!(long.layers(&work()).unwrap()[0], count - 1);
            assert_eq!(long.reach_from(&[1], &work()).unwrap().len(), 999_999);
            assert_eq!(long.articulation(&work()).unwrap().len(), 999_998);
        });
        run.unwrap().join().unwrap();
    });
    edges.push((count - 1, 0));
    let ring = graph(count, &edges);
    assert_eq!(ring.components(&work()).unwrap().count, 1);
    assert_eq!(ring.layers(&work()).unwrap()[7], 0);
    assert!(ring.articulation(&work()).unwrap().is_empty());
}

#[test]
fn dense_graphs_are_right() {
    let count = 1_500;
    let down: Edges = (0..count)
        .flat_map(|from| (0..from).map(move |to| (from, to)))
        .collect();
    let steps = graph(count, &down);
    assert!(
        steps
            .reach_counts(&work())
            .unwrap()
            .into_iter()
            .eq(0..count)
    );
    assert!(steps.layers(&work()).unwrap().into_iter().eq(0..count));
    let all: Edges = (0..count)
        .flat_map(|from| (0..count).map(move |to| (from, to)))
        .collect();
    let full = graph(count, &all);
    assert_eq!(full.components(&work()).unwrap().count, 1);
    assert_eq!(
        full.reach_counts(&work()).unwrap(),
        vec![count - 1; count as usize]
    );
    assert!(full.articulation(&work()).unwrap().is_empty());
}

#[test]
fn reach_of_50_000_nodes_stays_below_25_mebibytes() {
    let count = Graph::REACH_NODES;
    let table = super::reach::table_bytes(count);
    // Beside the table: cycles, members, places, marks and counts, below 8 numbers per node.
    let lists = 8 * 4 * u64::from(count);
    // Ten imports per module: 8 bytes for the pair and 4 for its place in the list.
    let links = 12 * 10 * u64::from(count);
    assert!(table + lists + links < 25 << 20, "{table} {lists} {links}");
    let own = graph(count, &chain(count));
    let reach = own.reach_counts(&work()).unwrap();
    assert!(reach.into_iter().eq((0..count).rev()));
    let over = graph(count + 1, &[]);
    assert_eq!(over.reach_counts(&work()), Err(Reason::TooLarge));
}

#[test]
fn twice_the_graph_costs_twice_the_steps() {
    let spent = |count: u32| {
        let own = graph(count, &chain(count));
        let work = work();
        own.components(&work).unwrap();
        own.layers(&work).unwrap();
        own.articulation(&work).unwrap();
        own.reach_from(&[0], &work).unwrap();
        work.spent()
    };
    let (once, twice) = (spent(10_000), spent(20_000));
    assert!(twice * 10 <= once * 22, "{once} {twice}");
}

#[test]
fn an_empty_tank_is_an_error_everywhere() {
    let own = graph(3, &chain(3));
    let limit = Err(Reason::WorkLimit);
    let empty = || Work::new(0, None, FactSet::default());
    assert_eq!(own.components(&empty()).map(|_| ()), limit);
    assert_eq!(own.reach_counts(&empty()).map(|_| ()), limit);
    assert_eq!(own.reach_from(&[0], &empty()).map(|_| ()), limit);
    assert_eq!(own.layers(&empty()).map(|_| ()), limit);
    assert_eq!(own.articulation(&empty()).map(|_| ()), limit);
}
