//! What the reader of Terraform gives.

use std::path::Path;
use std::sync::Arc;

use super::super::{FormatFile, Formats};
use crate::engine::Work;
use crate::engine::answer::Reason;
use crate::engine::facts::FactSet;

fn formats(text: &str) -> Formats {
    let path: Arc<Path> = Arc::from(Path::new("a.tf"));
    let mut formats = Formats::default();
    let work = Work::new(1_000_000, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    formats
}

/// Each block with its lines, and each entry below it.
fn rows(text: &str) -> Vec<String> {
    let formats = formats(text);
    assert_eq!(formats.gaps, []);
    let mut rows = Vec::new();
    for block in &formats.blocks {
        let lines = (block.lines.first, block.lines.last);
        rows.push(format!("{} {:?} {lines:?}", block.kind, block.labels));
        let entries = block.entries.iter();
        rows.extend(entries.map(|one| format!("{}={} {}", one.name, one.value.reveal(), one.line)));
    }
    rows
}

#[test]
fn a_block_gives_its_entries_with_those_of_the_blocks_inside() {
    let text = r#"
resource "aws_security_group" "web" {
  name = "web" // a comment
  ingress {
    from_port   = 22
    cidr_blocks = ["0.0.0.0/0", # "10.0.0.0/8"
      var.other]
  }
  ingress { from_port = 443 }
  provisioner "local-exec" { command = "echo ${upper("a}")}" }
}
"#;
    let expected = [
        "resource [\"aws_security_group\", \"web\"] (2, 11)",
        "name=web 3",
        "ingress= 4",
        "ingress.from_port=22 5",
        "ingress.cidr_blocks=[\"0.0.0.0/0\", var.other] 6",
        "ingress= 9",
        "ingress.from_port=443 9",
        "provisioner.local-exec= 10",
        "provisioner.local-exec.command=\"echo ${upper(\"a}\")}\" 10",
    ];
    assert_eq!(rows(text), expected);
}

#[test]
fn entries_outside_of_blocks_and_texts_of_lines_are_read() {
    let text =
        "a = 1\nb {\n  c = <<-EOF\n    } not the end\n  EOF\n}\nd = x ? {\n  e = 1 } : null\n";
    let expected = [
        "b [] (2, 6)",
        "c=<<-EOF\n    } not the end\n  EOF 3",
        " [] (1, 7)",
        "a=1 1",
        "d=x ? { e = 1 } : null 7",
    ];
    assert_eq!(rows(text), expected);
}

#[test]
fn what_is_not_known_is_a_gap() {
    for text in [
        "a {",
        "a }",
        "a = ",
        "a = [1",
        "a = (1]",
        "a = \"b",
        "a = <<E\n",
        "{\"a\": 1}",
        "/* a",
    ] {
        let formats = formats(text);
        assert_eq!(formats.gaps[0].reason, Reason::UnknownForm, "{text}");
        assert_eq!(formats.blocks, [], "{text}");
    }
}
