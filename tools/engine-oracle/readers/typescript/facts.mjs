import ts from "typescript";
import { memberOf, nameOf } from "./names.mjs";

const LITERALS = new Map([
  [ts.SyntaxKind.StringLiteral, "text"],
  [ts.SyntaxKind.NoSubstitutionTemplateLiteral, "text"],
  [ts.SyntaxKind.NumericLiteral, "number"],
  [ts.SyntaxKind.BigIntLiteral, "number"],
  [ts.SyntaxKind.RegularExpressionLiteral, "regex"],
  [ts.SyntaxKind.TemplateExpression, "template"],
  [ts.SyntaxKind.TemplateLiteralType, "template"],
]);
const WORDS = new Map([
  [ts.SyntaxKind.ThisKeyword, "this"],
  [ts.SyntaxKind.SuperKeyword, "super"],
  [ts.SyntaxKind.ImportKeyword, "import"],
]);

/** The names of a callee and a place on the line of the last one. */
function chain(callee, tree) {
  const names = [];
  let place = -1;
  let node = callee;
  for (;;) {
    if (ts.isParenthesizedExpression(node) || ts.isNonNullExpression(node) || ts.isExpressionWithTypeArguments(node)) {
      node = node.expression;
    } else if (ts.isPropertyAccessExpression(node)) {
      names.push(node.name.getText(tree));
      if (place < 0) place = node.name.end - 1;
      node = node.expression;
    } else break;
  }
  names.push(ts.isIdentifier(node) ? node.getText(tree) : (WORDS.get(node.kind) ?? "?"));
  return [names.reverse().join("."), place < 0 ? node.end - 1 : place];
}

/** [name, alias, type only] for each name of an import or export with a path. */
function importedNames(node, tree) {
  const text = (part) => part?.getText(tree) ?? "";
  const each = (list, all) => list.elements.map((one) =>
    [text(one.propertyName ?? one.name), one.propertyName ? text(one.name) : "", all || one.isTypeOnly]);
  if (ts.isExportDeclaration(node)) {
    const { exportClause: clause, isTypeOnly: all } = node;
    if (!clause) return [["*", "", all]];
    return ts.isNamespaceExport(clause) ? [["*", text(clause.name), all]] : each(clause, all);
  }
  const clause = node.importClause;
  if (!clause) return [];
  const all = clause.isTypeOnly;
  const names = clause.name ? [["default", text(clause.name), all]] : [];
  const bound = clause.namedBindings;
  if (!bound) return names;
  return names.concat(ts.isNamespaceImport(bound) ? [["*", text(bound.name), all]] : each(bound, all));
}

function typeForm(node) {
  if (ts.isInterfaceDeclaration(node)) return "interface";
  if (ts.isTypeAliasDeclaration(node)) return "alias";
  if (ts.isEnumDeclaration(node)) return "enum";
  return ts.isClassLike(node) ? "class" : "";
}

export function facts(tree, path, line) {
  const found = [];
  const start = (node) => line(node.getStart(tree));
  // `export` and `type` can stand before; the keyword itself follows the modifiers.
  const keyword = (node) => line(node.modifiers ? ts.skipTrivia(tree.text, node.modifiers.end) : node.getStart(tree));

  function addImport(at, form, module, [name, alias, typeOnly] = ["", "", false]) {
    found.push({ kind: "import", path, line: at, form, module, name, alias, level: 0, type_only: typeOnly });
  }

  function withPath(node, form) {
    const names = importedNames(node, tree);
    for (const name of names.length ? names : [undefined]) addImport(keyword(node), form, node.moduleSpecifier.text, name);
    // `with { type: "json" }` holds texts of its own.
    if (node.attributes) visit(node.attributes);
  }

  function addCall(form, callee, args) {
    const [text, place] = chain(callee, tree);
    found.push({ kind: "call", path, line: line(place), form, callee: text, args });
    return text;
  }

  function call(node) {
    const callee = addCall("call", node.expression, node.arguments.length);
    const [first] = node.arguments;
    const forms = { import: "dynamic", require: "require" };
    if (Object.hasOwn(forms, callee) && first && ts.isStringLiteralLike(first)) {
      addImport(line(node.expression.getStart(tree)), forms[callee], first.text);
    }
  }

  function addType(node) {
    const form = typeForm(node);
    const name = form && nameOf(node, tree);
    if (name) found.push({ kind: "type", path, line: start(node.name ?? memberOf(node) ?? node.parent.name), form, name });
  }

  function visit(node) {
    if (ts.isImportDeclaration(node)) return withPath(node, "import");
    if (ts.isExportDeclaration(node) && node.moduleSpecifier) return withPath(node, "export");
    if (ts.isImportEqualsDeclaration(node) && ts.isExternalModuleReference(node.moduleReference)) {
      const module = node.moduleReference.expression.text;
      return addImport(keyword(node), "require", module, ["", node.name.getText(tree), node.isTypeOnly]);
    }
    if (ts.isImportTypeNode(node)) {
      const module = node.argument.literal?.text ?? "";
      addImport(start(node), "type", module, ["", "", true]);
      return ts.forEachChild(node, (child) => void (child === node.argument || visit(child)));
    }
    if (ts.isCallExpression(node)) call(node);
    else if (ts.isNewExpression(node)) addCall("new", node.expression, node.arguments?.length ?? 0);
    else if (ts.isTaggedTemplateExpression(node)) addCall("tag", node.tag, 0);
    const form = LITERALS.get(node.kind);
    if (form) found.push({ kind: "literal", path, line: start(node), form, text: node.getText(tree) });
    addType(node);
    // forEachChild stops at the first answer, so this must not return one.
    ts.forEachChild(node, (child) => void visit(child));
    return undefined;
  }

  ts.forEachChild(tree, (child) => void visit(child));
  return found;
}
