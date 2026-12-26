//! The common form for Rust files, from `syn`. See ../../README.md.

mod facts;
mod row;
mod shape;

use std::ffi::OsStr;
use std::io::{self, BufWriter, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs, thread};

use row::Row;

/// Long chains such as `a + b + ...` nest the tree as deep as they are long.
const STACK: usize = 1 << 30;
const VERSION: &str = "syn 3.0.10";

/// What is known about a file that `syn` did not read.
struct Refused {
    line: usize,
    reason: String,
    utf8: bool,
}

impl Refused {
    fn new(line: usize, reason: impl ToString, utf8: bool) -> Self {
        let reason = reason.to_string();
        Self { line, reason, utf8 }
    }
}

fn read(file: &Path, name: &str, facts: bool) -> Result<Vec<Row>, Refused> {
    let bytes = fs::read(file).map_err(|error| Refused::new(0, error, true))?;
    let text = str::from_utf8(&bytes).map_err(|error| {
        let before = &bytes[..error.valid_up_to()];
        let line = 1 + before.iter().filter(|&&byte| byte == b'\n').count();
        Refused::new(line, "bytes that are not UTF-8", false)
    })?;
    let work = || {
        let tree = syn::parse_file(text)
            .map_err(|error| Refused::new(error.span().start().line, &error, true))?;
        Ok(if facts {
            facts::facts(&tree, name)
        } else {
            shape::shape(&tree, name)
        })
    };
    let found = panic::catch_unwind(AssertUnwindSafe(work));
    // `proc-macro2` keeps the text of every file until it is told to forget it.
    proc_macro2::extra::invalidate_current_thread_spans();
    found.unwrap_or_else(|_| Err(Refused::new(0, "the parser panicked", true)))
}

fn run(facts: bool, root: &Path) -> io::Result<()> {
    let mut list = Vec::new();
    io::stdin().read_to_end(&mut list)?;
    let mut out = BufWriter::new(io::stdout().lock());
    for path in list
        .split(|&byte| byte == 0)
        .filter(|path| !path.is_empty())
    {
        let name = String::from_utf8_lossy(path);
        let answer = read(&root.join(OsStr::from_bytes(path)), &name, facts);
        let file = Row::new("file", &name);
        let (file, found) = match answer {
            Ok(found) => {
                let file = file
                    .text("status", "read")
                    .number("line", 0)
                    .text("reason", "");
                (file.flag("utf8", true), found)
            }
            Err(why) => {
                let file = file.text("status", "refused").number("line", why.line);
                (
                    file.text("reason", &why.reason).flag("utf8", why.utf8),
                    Vec::new(),
                )
            }
        };
        for row in std::iter::once(file).chain(found) {
            out.write_all(row.finish().as_bytes())?;
        }
    }
    out.flush()
}

fn main() -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let (facts, root) = match arguments.as_slice() {
        [only] if only == "--version" => {
            println!("{VERSION}");
            return ExitCode::SUCCESS;
        }
        [mode, root] if mode == "facts" || mode == "functions" => (mode == "facts", root.clone()),
        _ => {
            eprintln!("use: engine-oracle-rust functions|facts <root>");
            return ExitCode::from(2);
        }
    };
    // A panic is told in the line of its file.
    panic::set_hook(Box::new(|_| {}));
    let worker = thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || run(facts, Path::new(&root)));
    match worker.map(thread::JoinHandle::join) {
        Ok(Ok(Ok(()))) => ExitCode::SUCCESS,
        Ok(Ok(Err(error))) | Err(error) => {
            eprintln!("engine-oracle-rust: {error}");
            ExitCode::FAILURE
        }
        Ok(Err(_)) => {
            eprintln!("engine-oracle-rust: panicked");
            ExitCode::FAILURE
        }
    }
}
