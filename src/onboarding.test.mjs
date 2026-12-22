import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import ts from "typescript";

const source = await readFile(new URL("./onboarding.ts", import.meta.url), "utf8");
const javascript = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 },
}).outputText;
const { Onboarding } = await import(`data:text/javascript;base64,${Buffer.from(javascript).toString("base64")}`);

function profile() {
  const values = new Map();
  return {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, value),
  };
}

function reachJpeg(flow) {
  flow.answer(true);
  assert.equal(flow.step, "welcome");
  flow.next();
  assert.equal(flow.step, "overview");
  flow.next();
  assert.equal(flow.step, "jpeg");
}

test("No skips and remembers the decision", () => {
  const storage = profile();
  const flow = new Onboarding(storage, async () => null, () => {}, () => {});
  assert.equal(flow.step, "question");
  flow.answer(false);
  assert.equal(flow.step, "editor");
  assert.equal(storage.getItem("polyme.onboarding.v1"), "skip");
  assert.equal(new Onboarding(storage).step, "editor");
});

test("Yes follows the required steps, preserves selections and finishes with all sources", async () => {
  const storage = profile();
  let session = { jpeg: null, pdf: null, html: null };
  let calls = 0;
  const flow = new Onboarding(storage, async (slot) => {
    calls++;
    session = { ...session, [slot]: `file.${slot}` };
    return session;
  }, (snapshot) => { session = snapshot; }, () => {});
  reachJpeg(flow);
  assert.equal(storage.getItem("polyme.onboarding.v1"), null);
  flow.next();
  assert.equal(flow.step, "jpeg");
  await flow.choose();
  flow.next();
  assert.equal(flow.step, "pdf");
  await flow.choose();
  flow.back();
  assert.equal(flow.selected.jpeg, "file.jpeg");
  flow.next();
  assert.equal(flow.selected.pdf, "file.pdf");
  flow.next();
  assert.equal(flow.step, "html");
  flow.next();
  assert.equal(flow.step, "html");
  await flow.choose();
  flow.next();
  assert.equal(flow.step, "editor");
  assert.deepEqual(session, { jpeg: "file.jpeg", pdf: "file.pdf", html: "file.html" });
  assert.equal(calls, 3);
  assert.equal(storage.getItem("polyme.onboarding.v1"), "finish");
  assert.equal(new Onboarding(storage).step, "editor");
});

test("cancel, rejection and concurrent requests stay on the current step", async () => {
  let resolve;
  let calls = 0;
  let accepted = 0;
  const flow = new Onboarding(null, () => {
    calls++;
    if (calls === 1) return new Promise((done) => { resolve = done; });
    return Promise.reject(new Error("Invalid JPEG"));
  }, () => accepted++, () => {});
  reachJpeg(flow);
  const pending = flow.choose();
  await flow.choose();
  flow.next();
  flow.back();
  assert.equal(flow.step, "jpeg");
  assert.equal(calls, 1);
  resolve(null);
  await pending;
  assert.match(flow.error, /canceled/);
  await flow.choose();
  assert.match(flow.error, /Invalid JPEG/);
  assert.equal(accepted, 0);
  assert.equal(flow.selected.jpeg, null);
  flow.next();
  assert.equal(flow.step, "jpeg");
});

test("unavailable storage does not block entry", () => {
  const unavailable = {
    getItem() { throw new Error("Unavailable"); },
    setItem() { throw new Error("Unavailable"); },
  };
  const flow = new Onboarding(unavailable, async () => null, () => {}, () => {});
  flow.answer(false);
  assert.equal(flow.step, "editor");
});

test("built markup and entry point wire onboarding to the shared native imports", async () => {
  const markup = await readFile(new URL("../dist/index.html", import.meta.url), "utf8");
  const entry = await readFile(new URL("./main.ts", import.meta.url), "utf8");
  for (const id of ["onboarding", "onboarding-title", "onboarding-art", "onboarding-file",
    "onboarding-error", "onboarding-back", "onboarding-no", "onboarding-yes",
    "onboarding-choose", "onboarding-next", "workspace-shell"]) {
    assert.ok(markup.includes(`id="${id}"`), id);
  }
  assert.match(entry, /onboardingNo\.addEventListener\("click", \(\) => onboarding\?\.answer\(false\)\)/);
  assert.match(entry, /onboardingYes\.addEventListener\("click", \(\) => onboarding\?\.answer\(true\)\)/);
  assert.match(entry, /onboardingChoose\.addEventListener\("click", \(\) => \{ void onboarding\?\.choose\(\); \}\)/);
  assert.match(entry, /invoke<Snapshot \| null>\(importCommands\[slot\]\)/);
  assert.match(entry, /invoke<Snapshot \| null>\(importCommands\[source\]\)/);
  assert.match(entry, /jpeg: "import_image", pdf: "import_pdf", html: "import_html"/);
  assert.match(entry, /slot === "jpeg" \? "JPG"/);
});
