// The common form for TypeScript and JavaScript files, from the TypeScript compiler. See ../../README.md.
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { isUtf8 } from "node:buffer";
import { text } from "node:stream/consumers";
import { isMainThread, Worker, workerData } from "node:worker_threads";
import ts from "typescript";
import { facts } from "./facts.mjs";
import { shape } from "./shape.mjs";

// Long chains such as `a + b + ...` nest the tree as deep as they are long.
const STACK_MB = 900;

/** Line numbers that count line feeds alone; the compiler also counts CR, U+2028 and U+2029. */
function lineCounter(source) {
  const starts = [0];
  for (let at = source.indexOf("\n"); at !== -1; at = source.indexOf("\n", at + 1)) starts.push(at + 1);
  return (offset) => {
    let low = 0;
    let high = starts.length;
    while (high - low > 1) {
      const middle = (low + high) >> 1;
      if (starts[middle] <= offset) low = middle;
      else high = middle;
    }
    return low + 1;
  };
}

function read(root, name, mode) {
  const file = { kind: "file", path: name, status: "refused", line: 0, reason: "", utf8: true };
  try {
    const bytes = fs.readFileSync(path.join(root, name));
    file.utf8 = isUtf8(bytes);
    const tree = ts.createSourceFile(name, bytes.toString("utf8"), ts.ScriptTarget.Latest, true);
    const line = lineCounter(tree.text);
    const [error] = tree.parseDiagnostics;
    if (error) {
      const reason = ts.flattenDiagnosticMessageText(error.messageText, " ");
      return [{ ...file, line: line(error.start), reason }];
    }
    const found = (mode === "facts" ? facts : shape)(tree, name, line);
    return [{ ...file, status: "read" }, ...found];
  } catch (error) {
    return [{ ...file, reason: `${error.name}: ${error.message}` }];
  }
}

const pause = new Int32Array(new SharedArrayBuffer(4));

function write(lines) {
  let rest = Buffer.from(lines);
  while (rest.length > 0) {
    try {
      rest = rest.subarray(fs.writeSync(1, rest));
    } catch (error) {
      // Node makes the pipe non-blocking when a worker starts, so a full pipe is reported as an error.
      if (error.code !== "EAGAIN") throw error;
      Atomics.wait(pause, 0, 0, 1);
    }
  }
}

function work({ mode, root, names }) {
  for (const name of names) {
    write(`${read(root, name, mode).map((record) => JSON.stringify(record)).join("\n")}\n`);
  }
}

if (!isMainThread) {
  work(workerData);
} else if (process.argv[2] === "--version") {
  console.log(`typescript ${ts.version}`);
} else {
  const [, , mode, root] = process.argv;
  const names = (await text(process.stdin)).split("\0").filter(Boolean);
  // Only a worker can be given a larger stack safely.
  const resourceLimits = { stackSizeMb: STACK_MB, maxOldGenerationSizeMb: 8192 };
  const worker = new Worker(new URL(import.meta.url), { workerData: { mode, root, names }, resourceLimits });
  worker.on("error", (error) => {
    console.error(error);
    process.exitCode = 1;
  });
}
