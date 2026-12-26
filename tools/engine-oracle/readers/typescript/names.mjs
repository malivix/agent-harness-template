import ts from "typescript";

/** The name as written. The language names a closure or class after the variable or property it is the value of. */
export function nameOf(node, tree) {
  if (node.name) return node.name.getText(tree);
  if (ts.isConstructorDeclaration(node)) return "constructor";
  const around = node.parent;
  const takesName =
    (ts.isVariableDeclaration(around) && ts.isIdentifier(around.name)) ||
    ts.isPropertyAssignment(around) ||
    ts.isPropertyDeclaration(around);
  const named = ts.isArrowFunction(node) || ts.isFunctionExpression(node) || ts.isClassExpression(node);
  return named && takesName && around.initializer === node ? around.name.getText(tree) : "";
}
