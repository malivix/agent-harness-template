//! The example of section C.7 of the design.

use super::Declared;

const EXAMPLE: &str = r#"
[layers]
order = [["src/api/**"], ["src/core/**"], ["src/store/**"]]
[[critical]]
path = "src/core/price.rs"
function = "total"
[[service]]
name = "orders"
availability = 0.999
calls = [{ to = "stock", timeout_ms = 300, tries = 2, optional = true }]
[[table]]
name = "refund"
columns = { paid = [true, false], sent = [true, false] }
rows = [{ paid = true, sent = "*", then = "refund" }, { paid = false, sent = "*", then = "refuse" }]
[[states]]
name = "order"
type = "OrderState"
allowed = [["open", "paid"], ["paid", "sent"]]
[[data]]
field = "users.email"
purpose = "login"
keep_days = 30
sinks = ["mail"]
[[option]]
name = "new_cart"
values = ["on", "off"]
owner = "shop"
until = "2030-01-01"
[[limit]]
row = "query-time"
place = "orders.by_user"
value = 50
unit = "ms"
[[rule]]
name = "one owner"
store = "orders"
query = "select count(*) from orders where owner is null"
[[test_system]]
address = "http://127.0.0.1:8080"
[[allow]]
row = "new-copies"
place = "src/a.rs"
reason = "Two forms of one table."
until = "2030-01-01"
"#;

#[test]
fn the_example_is_read_in_full() {
    let declared: Declared = toml::from_str(EXAMPLE).unwrap();
    assert_eq!(declared.layers.order.len(), 3);
    assert_eq!(declared.services[0].calls[0].timeout_ms, Some(300));
    assert_eq!(declared.tables[0].rows[0]["then"].as_str(), Some("refund"));
    assert_eq!(
        declared.states[0].allowed[1],
        ("paid".into(), "sent".into())
    );
    assert_eq!(declared.allowed[0].row, "new-copies");
}

#[test]
fn an_unknown_key_is_an_error() {
    let error = |text: &str| toml::from_str::<Declared>(text).unwrap_err().to_string();
    assert!(error("[layer]\norder = []").contains("layer"));
    let extra = EXAMPLE.replace("optional = true", "optional = true, retry = 1");
    assert!(error(&extra).contains("retry"));
}
