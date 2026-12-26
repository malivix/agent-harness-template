// Written by hand; the right answers stand in shape.functions.
class Table<T> {
  size = this.size ? 1 : 2;
  read = (a: number) => a > 1 && a;
  #hidden = function () {};
  static { if (Table) { } }
  constructor(a: number);
  constructor(private a: number = a ? 1 : 2) { }
  @wrap(() => 1)
  static
  async add(a?: number): Promise<number> {
    if (a > 1 && a < 9 || a === 20) {
      return 1;
    } else if (a === 3) {
      return 2;
    } else {
      if (a?.b) return 3;
    }
    a ||= 1; a &&= 2; a ??= 3;
    return a ?? 4;
  }
  get [Symbol.name]() { return 1; }
  'quoted key'() { }
  abstract far(): void;
}

function over(a: string): void;
export async function
over(a: any) {
  switch (a) {
    case 1:
    case 2:
      return 1;
    default:
  }
  switch (a) {
    case 1: try { if (a) { } } catch { for (;;) { } } finally { do { } while (a); }
  }
}

export default function () {
  for (const a of []) for (const b in a) for (let i = 0; i < 1; i++) while (true) { }
}

const api = {
  run() { return [1].map((x) => x ? 1 : 2); },
  stop: async () => { },
  wrapped: memo(() => 1),
  ['a' + 1]: function named() { },
};
const Maker = class { make() { } };
let later;
later = () => { };
type Test<A> = A extends string ? 1 : 2;
declare function ambient(): void;
interface Shape { area(): number }
function outer() { const inner = () => { function deep() { } }; }
api.extra = () => { };
api['more'] = function () { };
api.none = memo(() => 1);
exports.default = () => { };
