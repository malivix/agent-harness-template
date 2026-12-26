//! Broken files: no input may stop the reader in another way than with a reason.

use super::super::super::super::answer::Reason;
use super::super::super::super::facts::{NodeKind, SourceLanguage, Tokens};
use super::{Read, read_markup, try_read};
use crate::fixture::Random;

const FILE: &str = r#"#!/usr/bin/env node
import a, { b as c, type D } from "./d";
export * from './e';
/** A shop. */
@service({ name: 'shop' })
export abstract class Shop<T extends object = {}> extends Base<T> implements Open, Closed {
  static readonly #count = 0x1F;
  private items?: Map<string, Array<T>> = new Map();
  constructor(private readonly log: Log, ...rest: unknown[]) { super(); }
  get size(): number { return this.items?.size ?? 0; }
  async *walk(from = 1, { step, ...more }: Options = {}): AsyncGenerator<T> {
    outer: for (let i = from, j = 9; i < j && !more.done; i += step) {
      if (i % 2 === 0) continue outer; else if (i > 1_000) break;
      else yield await this.load(`item-${i}/${`${j}`.trim()}`);
    }
  }
}
type Kind = 'a' | "b" | -1;
interface Named { name: string; call<K>(key: K, ...rest: K[]): asserts key is K }
enum Color { Red = 1, Green = Red << 2 }
const pick = <T,>(list: T[], test: (one: T) => boolean): T | undefined => list.filter(test)[0]!;
const view = (rows: Row[]) => (
  <Table.Body data-kind="x" rows={rows} {...props}>
    text &amp; more {rows.map((row) => <tr key={row.id}><td>{row.a / row.b}</td></tr>)}
    <br />{/* nothing */}
  </Table.Body>
);
export function parse(text: string) {
  const found = /^[/\]]+(\d)$/giu.exec(text) as RegExpExecArray | null;
  try { [a.b, c] = found ? [1, () => 2] : JSON.parse(text); }
  catch (error) { throw new Error('bad', { cause: error }); } finally { a?.b?.(); }
  switch (typeof text) { case 'x': case "y": return 1; default: do { c++ } while (c < 5) }
}
"#;

#[test]
fn the_file_itself_is_understood() {
    let read = read_markup(FILE);
    assert_eq!(
        read.gaps(),
        0,
        "{:?} {:?}",
        read.tokens.gaps,
        read.tree.gaps
    );
    assert_sound(&read);
}

/// Cuts, flips, drops or joins a part of the file.
fn change(random: &mut Random) -> Vec<u8> {
    let mut text = FILE.as_bytes().to_vec();
    let size = u32::try_from(text.len()).expect("a small file");
    let place = random.below(size) as usize;
    let other = random.below(size) as usize;
    match random.below(4) {
        0 => text.truncate(place),
        1 => text[place] ^= 1 << random.below(8),
        2 => {
            let end = text.len().min(place + 1 + other % 20);
            text.drain(place..end);
        }
        _ => {
            text.truncate(place);
            text.extend_from_slice(&FILE.as_bytes()[other..]);
        }
    }
    text
}

/// Each byte is in a token, a comment or a gap, or it is a space between them.
fn assert_round_trip(read: &Read<'_>) {
    let tokens = &read.tokens;
    let mut spans: Vec<(u32, u32)> = (0..tokens.len())
        .map(|index| (tokens.start[index], tokens.end[index]))
        .collect();
    assert!(spans.is_sorted_by(|one, next| one.1 <= next.0));
    spans.extend(tokens.comments.iter().map(|span| (span.start, span.end)));
    spans.extend(tokens.gaps.iter().map(|span| (span.start, span.end)));
    spans.sort_unstable();
    let mut place = 0;
    let mut copy = Vec::new();
    for (start, end) in spans {
        if place < start {
            let between = &read.text[place as usize..start as usize];
            let between_text = std::str::from_utf8(between).expect("spaces are text");
            assert!(
                between_text.chars().all(char::is_whitespace),
                "{between_text:?}"
            );
            copy.extend_from_slice(between);
            place = start;
        }
        if place < end {
            copy.extend_from_slice(&read.text[place as usize..end as usize]);
            place = end;
        }
    }
    assert_eq!(copy, read.text);
}

/// The nodes lie inside each other, and each mark points at a node of its kind.
fn assert_sound(read: &Read<'_>) {
    assert_round_trip(read);
    let tree = &read.tree;
    let mut ends = vec![tree.nodes.len()];
    for (index, node) in tree.nodes.iter().enumerate() {
        while ends.last().is_some_and(|&end| end <= index) {
            ends.pop();
        }
        let end = index + 1 + node.size as usize;
        assert!(ends.last().is_some_and(|&outer| end <= outer));
        ends.push(end);
        assert_ne!(node.token, Tokens::NONE);
    }
    let kind = |index: u32| tree.nodes[index as usize].kind;
    assert!(
        tree.functions
            .iter()
            .all(|one| kind(one.node.0) == NodeKind::Function)
    );
    assert!(
        tree.closures
            .iter()
            .all(|one| kind(one.node.0) == NodeKind::Closure)
    );
    assert!(
        tree.calls
            .iter()
            .all(|one| kind(one.node.0) == NodeKind::Call)
    );
}

#[test]
fn broken_files_never_stop_the_reader() {
    let mut random = Random::new(15);
    for _ in 0..4_000 {
        let text = change(&mut random);
        for language in [SourceLanguage::Script, SourceLanguage::TypeScript] {
            match try_read(language, &text) {
                Ok(read) => assert_sound(&read),
                Err(reason) => assert_eq!(reason, Reason::NotText),
            }
        }
    }
}
