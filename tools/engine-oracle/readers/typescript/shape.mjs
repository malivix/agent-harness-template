import ts from "typescript";
import { nameOf } from "./names.mjs";

const COUNTS = ["ifs", "loops", "endless", "switches", "arms", "defaults", "ternaries", "handlers",
  "list_loops", "list_filters", "ands", "ors", "coalesces"];
const OPERATORS = new Map([
  [ts.SyntaxKind.AmpersandAmpersandToken, "ands"],
  [ts.SyntaxKind.AmpersandAmpersandEqualsToken, "ands"],
  [ts.SyntaxKind.BarBarToken, "ors"],
  [ts.SyntaxKind.BarBarEqualsToken, "ors"],
  [ts.SyntaxKind.QuestionQuestionToken, "coalesces"],
  [ts.SyntaxKind.QuestionQuestionEqualsToken, "coalesces"],
]);

const hasBody = (node) => ts.isFunctionLike(node) && node.body !== undefined;
const isClosure = (node) => ts.isArrowFunction(node) || ts.isFunctionExpression(node);
const isLoop = (node) => ts.isIterationStatement(node, false);

function emptyRecord() {
  const record = { kind: "function", path: "", first: 0, last: 0, role: "", name: "", owner: "", decisions: 0, depth: 0 };
  for (const name of COUNTS) record[name] = 0;
  return record;
}

/** Where the span of a function starts: behind decorators and words such as `export` or `static`. */
function firstToken(node, tree) {
  if (ts.isArrowFunction(node)) return node.getStart(tree);
  if (ts.isMethodDeclaration(node) || ts.isAccessor(node)) return node.name.getStart(tree);
  return node.modifiers ? ts.skipTrivia(tree.text, node.modifiers.end) : node.getStart(tree);
}

export function shape(tree, path, line) {
  const found = [];
  // What stands outside every function is counted into a record that nobody prints.
  const nobody = { inside: emptyRecord(), owner: "", depth: 0 };
  const children = (node, around) => ts.forEachChild(node, (child) => visit(child, around));

  function open(around) {
    const depth = around.depth + 1;
    around.inside.depth = Math.max(around.inside.depth, depth);
    return { ...around, depth };
  }

  function visit(node, around) {
    if (hasBody(node)) enterFunction(node, around);
    else if (ts.isClassLike(node)) withoutModifiers(node, around, { ...around, owner: nameOf(node, tree) || around.owner });
    else if (ts.isIfStatement(node)) chain(node, open(around));
    else if (isLoop(node)) loop(node, open(around));
    else if (ts.isSwitchStatement(node)) choice(node, open(around));
    else if (ts.isTryStatement(node)) children(node, open(around));
    else {
      simple(node, around.inside);
      children(node, around);
    }
  }

  function simple(node, inside) {
    if (ts.isConditionalExpression(node)) {
      inside.ternaries += 1;
      inside.decisions += 1;
    } else if (ts.isCatchClause(node)) {
      inside.handlers += 1;
    } else if (ts.isBinaryExpression(node)) {
      const name = OPERATORS.get(node.operatorToken.kind);
      if (name) inside[name] += 1;
    }
  }

  // Decorators stand before the span, so they belong to the code around it.
  function withoutModifiers(node, around, within) {
    const before = new Set(node.modifiers);
    ts.forEachChild(node, (child) => visit(child, before.has(child) ? around : within));
  }

  function enterFunction(node, around) {
    const record = emptyRecord();
    const name = nameOf(node, tree);
    Object.assign(record, {
      path, name, owner: around.owner, role: isClosure(node) ? "closure" : "function",
      first: line(firstToken(node, tree)), last: line(node.end - 1),
    });
    // Decorators come first in the text, so their closures come first in the list.
    for (const word of node.modifiers ?? []) visit(word, around);
    found.push(record);
    const before = new Set(node.modifiers);
    const within = { inside: record, owner: name || around.owner, depth: 0 };
    ts.forEachChild(node, (child) => {
      if (!before.has(child)) visit(child, within);
    });
  }

  function chain(node, around) {
    let current = node;
    for (;;) {
      around.inside.ifs += 1;
      around.inside.decisions += 1;
      visit(current.expression, around);
      visit(current.thenStatement, around);
      if (!current.elseStatement || !ts.isIfStatement(current.elseStatement)) break;
      current = current.elseStatement;
    }
    if (current.elseStatement) visit(current.elseStatement, around);
  }

  function loop(node, around) {
    if (ts.isForStatement(node) && !node.condition) around.inside.endless += 1;
    else {
      around.inside.loops += 1;
      around.inside.decisions += 1;
    }
    children(node, around);
  }

  function choice(node, around) {
    const { clauses } = node.caseBlock;
    const defaults = clauses.filter(ts.isDefaultClause).length;
    around.inside.switches += 1;
    around.inside.arms += clauses.length;
    around.inside.defaults += defaults;
    // Without a default a value that fits no arm passes by, which is one more way.
    around.inside.decisions += clauses.length - (defaults ? 1 : 0);
    children(node, around);
  }

  children(tree, nobody);
  return found;
}
