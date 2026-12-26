import ts from "typescript";

const ASSIGNS = new Set([
  ts.SyntaxKind.EqualsToken, ts.SyntaxKind.BarBarEqualsToken,
  ts.SyntaxKind.AmpersandAmpersandEqualsToken, ts.SyntaxKind.QuestionQuestionEqualsToken,
]);

/** The name of the member that gets the closure or class as its whole value: `b` in `a.b = () => 1`. */
export function memberOf(node) {
  const around = node.parent;
  const named = ts.isArrowFunction(node) || ts.isFunctionExpression(node) || ts.isClassExpression(node);
  if (!named || !ts.isBinaryExpression(around) || around.right !== node) return undefined;
  if (!ASSIGNS.has(around.operatorToken.kind)) return undefined;
  const target = around.left;
  if (ts.isPropertyAccessExpression(target)) return target.name;
  const isText = ts.isElementAccessExpression(target) && ts.isStringLiteral(target.argumentExpression);
  return isText ? target.argumentExpression : undefined;
}

/** The name as written. The language names a closure or class after the variable or property it is the value of. A member that gets it names it too. */
export function nameOf(node, tree) {
  if (node.name) return node.name.getText(tree);
  if (ts.isConstructorDeclaration(node)) return "constructor";
  const around = node.parent;
  const member = memberOf(node);
  if (member) return member.getText(tree);
  const takesName =
    (ts.isVariableDeclaration(around) && ts.isIdentifier(around.name)) ||
    ts.isPropertyAssignment(around) ||
    ts.isPropertyDeclaration(around);
  const named = ts.isArrowFunction(node) || ts.isFunctionExpression(node) || ts.isClassExpression(node);
  return named && takesName && around.initializer === node ? around.name.getText(tree) : "";
}
