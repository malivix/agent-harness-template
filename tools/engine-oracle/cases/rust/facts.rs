use std::{fmt, io::{self, Read as R}};
pub use ::core::mem::*;
use solo;
extern crate alloc as heap;
mod child;
mod here {}

#[doc = "left out"]
struct Point { x: u8 }
enum Side { Left = 1 }
union Bits { a: u8 }
trait Shape { type Part; }
type Pair = (u8, u8);

fn calls(p: Point) {
    let _ = Some(1).map(|v| v);
    p.x.max::<u8>(2)
        .min(3);
    (p.f)(b'a', 'b');
    std::mem::drop(b"raw");
    <u8 as Shape>::area();
    list[0]();
    println!("{} {}", make(4), 1.5);
    /// not a literal
    let _ = r#"a "b""#;
}

fn more() {
    ::std::println!();
    grid::<-5>();
}
trait Both = Shape + Send;
extern "C" { type Hidden; }
