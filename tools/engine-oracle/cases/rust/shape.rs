//! Written by hand; the right answers stand in shape.functions.
struct Table<T>(T);

impl<T> Table<T> {
    #[inline]
    pub const
    fn add(&self, a: u8) -> u8 {
        if a > 1 && a < 9 || a == 20 {
            1
        } else if a == 3 {
            2
        } else {
            if a == 4 { 3 } else { 4 }
        }
    }
    fn r#type(&self) {}
}

trait Shape {
    fn area(&self) -> u8;
    fn double(&self) -> u8 { self.area() * 2 }
}

impl Shape for &'static [u8] {
    fn area(&self) -> u8 { 1 }
}

fn arms(x: Option<u8>) -> u8 {
    let Some(y) = x else { return 0 };
    match y {
        1 | 2 => 1,
        n if n > 5 => 2,
        _ => match x {
            Some(_) => 3,
            None => 4,
        },
    }
}

fn loops(list: &[u8]) {
    loop {
        while let Some(_) = list.first() {
            for _ in list { break; }
        }
    }
}

fn outer() -> u8 {
    const LIMIT: u8 = if true { 1 } else { 2 };
    fn inner(a: bool) -> u8 { if a { 1 } else { 2 } }
    let add = move |x: u8| {
        if x > 1 { x } else { 0 }
    };
    let task = async { if add(1) > 1 { 1 } else { 2 } };
    assert!(LIMIT > 1 && inner(true) > 1);
    drop(task);
    add(1)
}

fn empty(x: Never) { match x {} }
fn sized(a: [u8; if true { 1 } else { 2 }]) {}
extern "C" { fn far(); }
macro_rules! made { () => { fn hidden() { if true {} } } }
fn late(a: [u8; { || 1; 1 }]) where [u8; { || if true { 2 } else { 3 }; 1 }]: Sized {}
