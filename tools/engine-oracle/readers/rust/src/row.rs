//! One line of JSON, written field by field, so that no further package is needed.

use std::fmt::Write;

pub struct Row(String);

impl Row {
    pub fn new(kind: &str, path: &str) -> Self {
        Self(format!("{{\"kind\":\"{kind}\"")).text("path", path)
    }

    pub fn text(mut self, name: &str, value: &str) -> Self {
        self.0.push_str(&format!(",\"{name}\":\""));
        for letter in value.chars() {
            match letter {
                '"' | '\\' => self.0.extend(['\\', letter]),
                '\0'..='\x1f' => {
                    // Writing to a String cannot fail.
                    let _ = write!(self.0, "\\u{:04x}", u32::from(letter));
                }
                _ => self.0.push(letter),
            }
        }
        self.0.push('"');
        self
    }

    pub fn number(mut self, name: &str, value: usize) -> Self {
        self.0.push_str(&format!(",\"{name}\":{value}"));
        self
    }

    pub fn flag(mut self, name: &str, value: bool) -> Self {
        self.0.push_str(&format!(",\"{name}\":{value}"));
        self
    }

    pub fn finish(mut self) -> String {
        self.0.push_str("}\n");
        self.0
    }
}
