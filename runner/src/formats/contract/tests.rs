//! What the readers of contracts give.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use super::super::{Contract, ContractField, ContractKind, FormatFile, Formats};
use crate::engine::Work;
use crate::engine::answer::{Gap, LineRange, Reason};
use crate::engine::facts::FactSet;

fn formats(path: &str, text: &str) -> Formats {
    let path: Arc<Path> = Arc::from(Path::new(path));
    let mut formats = Formats::default();
    let work = Work::new(1_000_000, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    formats
}

fn contract(path: &str, text: &str) -> Contract {
    let mut formats = formats(path, text);
    assert_eq!(formats.gaps, []);
    formats.contracts.pop().unwrap()
}

fn short(field: &ContractField) -> String {
    let needed = if field.is_needed { "!" } else { "" };
    let number = field.number.map_or(String::new(), |n| format!(" #{n}"));
    format!("{}{needed}: {}{number}", field.name, field.written)
}

/// Each type as `name { field: type, ... } line`.
fn types(contract: &Contract) -> Vec<String> {
    let row = |fields: &[ContractField]| fields.iter().map(short).collect::<Vec<_>>().join(", ");
    let types = contract.types.iter();
    types
        .map(|one| format!("{} {{{}}} {}", one.name, row(&one.fields), one.line))
        .collect()
}

/// Each operation as `name (input) -> outputs line`.
fn operations(contract: &Contract) -> Vec<String> {
    let operations = contract.operations.iter();
    operations
        .map(|one| {
            let input: Vec<String> = one.input.iter().map(short).collect();
            let outputs = one.outputs.iter().map(|(name, written)| match written {
                Some(written) => format!("{name}: {written}"),
                None => name.clone(),
            });
            let outputs: Vec<String> = outputs.collect();
            let (input, outputs) = (input.join(", "), outputs.join(", "));
            format!("{} ({input}) -> {outputs} {}", one.name, one.line)
        })
        .collect()
}

const SHOP: &str = "\
openapi: 3.0.3
paths:
  /orders/{id}:
    parameters:
    - {name: id, in: path, required: true, schema: {type: string}}
    - {name: page, in: query, schema: {type: string}}
    get:
      parameters:
      - $ref: '#/components/parameters/Page'
      responses:
        '200':
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Order'}
          headers:
            X-Left: {schema: {type: integer}}
          links:
            next: {operationId: next}
        '404': {$ref: '#/components/responses/Missing'}
    put:
      requestBody:
        required: true
        content:
          application/json:
            schema:
              type: object
              required: [note]
              properties:
                note: {type: string, maxLength: 50, minLength: 1}
      responses:
        '204': {description: done}
components:
  parameters:
    Page: {name: page, in: query, schema: {type: integer, minimum: 1}}
  responses:
    Missing: {description: not there}
  schemas:
    Id: {type: string, format: uuid}
    Order:
      type: object
      additionalProperties: false
      required: [id]
      properties:
        id: {$ref: '#/components/schemas/Id'}
        state: {type: string, enum: [open, paid]}
        items: {type: array, maxItems: 9, items: {type: object, properties: {n: {type: [integer, 'null']}}}}
    Pet:
      allOf:
      - $ref: '#/components/schemas/Order'
      - {properties: {allOf: {type: string}}}
";

#[test]
fn an_open_api_file_gives_operations() {
    let contract = contract("api/openapi.yaml", SHOP);
    let expected = [
        "GET /orders/{id} (query.page: integer minimum=1, path.id!: string) -> \
         200 application/json: Order, 200 header X-Left: integer, 200 link next, 404 7",
        "PUT /orders/{id} (path.id!: string, query.page: string, \
         body application/json!: PUT /orders/{id} body application/json) -> 204 20",
    ];
    assert_eq!(operations(&contract), expected);
}

#[test]
fn an_open_api_file_gives_types() {
    let contract = contract("api/openapi.yaml", SHOP);
    let expected = [
        "Id {: string format=uuid} 38",
        "Order.state {open: , paid: , : string} 45",
        "Order.items[] {n: integer|null} 46",
        "Order {id!: Id, state: Order.state, items: [Order.items[]] maxItems=9, \
         : object additionalProperties=false} 39",
        "Pet.allOf.1 {allOf: string} 50",
        "Pet {(allOf): Order, (allOf): Pet.allOf.1} 47",
        "PUT /orders/{id} body application/json {note!: string maxLength=50 minLength=1} 25",
    ];
    assert_eq!(types(&contract), expected);
}

#[test]
fn a_part_that_is_not_understood_is_a_gap_at_its_lines() {
    let text = "\
openapi: 3.1.0
paths:
  /a:
    get:
      parameters:
      - $ref: 'other.yaml#/a'
      responses: {}
components:
  schemas:
    A:
      type: string
      not:
        enum: [x]
    B: {type: string}
";
    let formats = formats("spec.yaml", text);
    let path: Arc<Path> = Arc::from(Path::new("spec.yaml"));
    let gap = |first, last| Gap {
        path: Arc::clone(&path),
        lines: Some(LineRange { first, last }),
        reason: Reason::UnknownForm,
    };
    assert_eq!(formats.gaps, [gap(12, 13), gap(6, 6)]);
    // The file has a name of its own choice, so its nodes are there as well.
    assert_eq!(formats.yaml.len(), 1);
    let expected = ["A {: string} 10", "B {: string} 14"];
    assert_eq!(types(&formats.contracts[0]), expected);
}

#[test]
fn json_schema_gives_types() {
    let text = r##"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "properties": {"next": {"$ref": "#"}, "a": {"$ref": "#/$defs/A"}},
  "$defs": {"A": {"type": "integer"}}
}"##;
    let contract = contract("openapi.json", text);
    assert_eq!(types(&contract), ["A {: integer} 4", "# {next: #, a: A} 1"]);
}

#[test]
fn a_contract_without_a_reader_says_so() {
    for (path, text, reason) in [
        ("asyncapi.yaml", "asyncapi: 3.0.0", Reason::NotBuilt),
        ("events.yaml", "asyncapi: 3.0.0", Reason::NotBuilt),
        ("openapi.yaml", "swagger: '2.0'", Reason::UnknownForm),
        ("openapi.yaml", "", Reason::UnknownForm),
        ("a.proto", "message A { int32 b; }", Reason::UnknownForm),
        (
            "a.proto",
            "message A { B b = 1 [features.field_presence = LEGACY_REQUIRED]; }",
            Reason::UnknownForm,
        ),
        ("a.graphql", "type A { b }", Reason::UnknownForm),
        ("a.graphql", "type A { b: C", Reason::UnknownForm),
    ] {
        let formats = formats(path, text);
        let reasons: Vec<Reason> = formats.gaps.iter().map(|gap| gap.reason).collect();
        assert_eq!(reasons, [reason], "{text}");
        assert_eq!(formats.contracts, [], "{text}");
    }
}

#[test]
fn a_large_shared_part_costs_each_operation_its_size() {
    let mut text = "openapi: 3.0.0\ncomponents: {parameters: {P: {in: query, name: q".to_owned();
    for number in 0..500 {
        write!(text, ", x-{number}: 1").unwrap();
    }
    text.push_str("}}}\npaths:\n");
    for number in 0..5_000 {
        let shared = "{parameters: [$ref: '#/components/parameters/P']}";
        writeln!(text, "  /{number}: {{get: {shared}}}").unwrap();
    }
    let formats = formats("openapi.yaml", &text);
    assert_eq!(formats.gaps[0].reason, Reason::WorkLimit);
}

#[test]
fn protocol_buffers_give_types_and_operations() {
    let text = r#"
syntax = "proto3"; // a comment
package shop;
import "other.proto";
option go_package = "a;b";
message Order {
  reserved 2, 4 to 6;
  repeated .shop.Item items = 1 [deprecated = true];
  map<string, int64> counts = 0x10;
  oneof payment { string card = 7; Item gift = 8; }
  enum State { OPEN = 0; LOST = -1; }
  message Item { optional string name = 1; }
}
message Old { required int32 id = 1; optional group Part = 2 { optional int32 n = 1; } }
service Orders {
  rpc Get (Order) returns (stream Order) { option (a.b) = { get: "/x" }; }
}
"#;
    let contract = contract("a.proto", text);
    let expected = [
        "shop.Order.State {OPEN: 0 #0, LOST: -1} 11",
        "shop.Order.Item {name: optional string #1} 12",
        "shop.Order {items: repeated .shop.Item #1, counts: map<string,int64> #16, \
         card: oneof payment string #7, gift: oneof payment Item #8} 6",
        "shop.Old.Part {n: optional int32 #1} 14",
        "shop.Old {id!: required int32 #1, part: optional group Part #2} 14",
    ];
    assert_eq!(types(&contract), expected);
    let calls = ["shop.Orders.Get (request!: Order) -> response: stream Order 16"];
    assert_eq!(operations(&contract), calls);
}

/// Edition 2024: <https://protobuf.dev/programming-guides/symbol_visibility/>.
#[test]
fn a_message_can_have_its_visibility() {
    let text = "edition = \"2024\";\nlocal message A { local enum B { C = 0; } export d = 1; local export = 2; }\nexport enum E { F = 0; }\n";
    let expected = [
        "A.B {C: 0 #0} 2",
        "A {d: export #1, export: local #2} 2",
        "E {F: 0 #0} 3",
    ];
    assert_eq!(types(&contract("a.proto", text)), expected);
}

#[test]
fn graphql_gives_types_and_operations() {
    let text = r#"
"""A note with { and \""" in it"""
type Query { order(id: ID!, first: Int! = 10): Order @a(b: "}") }
type Order implements Node & Other { "note" id: ID! lines(all: [Line!]! = []): [Line!]! }
extend type Order { note: String }
enum State { OPEN PAID @deprecated }
union Thing = | Order | Line
input New { n: Int = -1 }
scalar Date # a comment
directive @a(b: String) repeatable on FIELD | OBJECT
"#;
    let contract = contract("a.graphql", text);
    let expected = [
        "Query {order: Order} 3",
        "Order {id!: ID!, lines!: [Line!]!} 4",
        "Order {note: String} 5",
        "State {OPEN: , PAID: } 6",
        "Thing {Order: , Line: } 7",
        "New {n: Int} 8",
        "Date {} 9",
    ];
    assert_eq!(types(&contract), expected);
    let calls = [
        "Query.order (id!: ID!, first: Int!) -> order: Order 3",
        "Order.lines (all: [Line!]!) -> lines: [Line!]! 4",
    ];
    assert_eq!(operations(&contract), calls);
}

#[test]
fn a_query_of_a_client_is_no_contract() {
    let formats = formats("a.graphql", "query A($b: Int = 1) { c(d: $b) { e } }");
    assert_eq!(formats, Formats::default());
}

/// A form without a reader is named, else nobody would know that its changes were not looked at.
#[test]
fn an_old_or_unbuilt_form_is_a_gap_and_a_named_schema_is_read() {
    for (path, text, reason) in [
        (
            "swagger.json",
            r#"{"swagger": "2.0", "paths": {}}"#,
            Reason::UnknownForm,
        ),
        ("a.avsc", r#"{"type": "record"}"#, Reason::NotBuilt),
    ] {
        let found = formats(path, text);
        let reasons: Vec<Reason> = found.gaps.iter().map(|gap| gap.reason).collect();
        assert_eq!((reasons, found.contracts), (vec![reason], vec![]), "{path}");
    }
    let schema = r#"{"$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object", "properties": {"id": {"type": "string"}}}"#;
    assert_eq!(contract("order.schema.json", schema).types.len(), 1);
    let bare = r#"{"type": "object", "properties": {"id": {"type": "string"}}}"#;
    assert_eq!(contract("order.schema.json", bare).types.len(), 1);
    assert_eq!(
        contract("order.schema.json", bare).kind,
        ContractKind::JsonSchema
    );
}
