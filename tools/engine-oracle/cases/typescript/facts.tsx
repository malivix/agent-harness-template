import D, { a as b, type c, default as d } from "m";
import * as ns from 'ns';
import "side";
import type { T } from "t";
import old = require("old");
export { x, y as z } from "e";
export * from "star";
export * as all from "all";
export { local };
export type { U } from "u";
type Far = import("far").Name;

class Point { "key" = 1; }
interface Shape { kind: "round" }
enum Side { Left }
const Named = class { };

async function calls(p: any) {
  await import("late");
  const r = require("req");
  p?.x!.max<number>(2)
    .min(-3, ...r);
  (p.f)(`plain`);
  p[0]();
  new Point;
  new ns.Point(1n);
  this.go(/a"b/g);
  String.raw`t ${p.g("in")} ${`deep`} end`;
  super.go();
  p.#hidden(true, null);
  return <div title="tip">text {"hole"}</div>;
}
import data from "./d.json" with { type: "json" };
export * from "./e.json" with { "type": 'json' };
