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

function clock() {
  let now = 0;
  const timers = [];
  return {
    schedule(callback, delay) { timers.push({ at: now + delay, callback }); },
    advance(duration) {
      const end = now + duration;
      while (timers.length && timers[0].at <= end) {
        const timer = timers.shift();
        now = timer.at;
        timer.callback();
      }
      now = end;
    },
    get count() { return timers.length; },
  };
}

function reachJpeg(flow, time) {
  flow.answer(true);
  assert.equal(flow.step, "welcome");
  time.advance(1799);
  assert.equal(flow.step, "welcome");
  time.advance(1);
  assert.equal(flow.step, "overview");
  time.advance(1999);
  assert.equal(flow.step, "overview");
  time.advance(1);
  assert.equal(flow.step, "jpeg");
  assert.equal(time.count, 0);
}

test("No skips immediately and remembers the decision", () => {
  const storage = profile();
  const time = clock();
  const flow = new Onboarding(storage, async () => null, () => {}, () => {}, time.schedule);
  flow.answer(false);
  assert.equal(flow.step, "editor");
  assert.equal(time.count, 0);
  assert.equal(storage.getItem("polyme.onboarding.v1"), "skip");
  assert.equal(new Onboarding(storage).step, "editor");
});

test("Yes times only the intro and successful imports immediately open the editor", async () => {
  const storage = profile();
  const time = clock();
  let session = { jpeg: null, pdf: null, html: null };
  let displayed;
  const calls = [];
  const flow = new Onboarding(storage, async (slot) => {
    calls.push(slot);
    session = { ...session, [slot]: `file.${slot}` };
    return session;
  }, (snapshot) => { displayed = snapshot; }, () => {}, time.schedule);
  reachJpeg(flow, time);
  time.advance(60000);
  assert.equal(flow.step, "jpeg");
  for (const [slot, next] of [["jpeg", "pdf"], ["pdf", "html"], ["html", "editor"]]) {
    await flow.choose();
    assert.equal(flow.step, next);
    assert.equal(time.count, 0);
    if (next !== "editor") {
      time.advance(60000);
      assert.equal(flow.step, next);
      assert.equal(storage.getItem("polyme.onboarding.v1"), null);
    }
  }
  assert.deepEqual(calls, ["jpeg", "pdf", "html"]);
  assert.deepEqual(displayed, { jpeg: "file.jpeg", pdf: "file.pdf", html: "file.html" });
  assert.equal(storage.getItem("polyme.onboarding.v1"), "finish");
  assert.equal(new Onboarding(storage).step, "editor");
});

test("cancel, rejection, missing slots and concurrent picks retain position", async () => {
  let resolve;
  let calls = 0;
  let accepted = 0;
  const time = clock();
  const flow = new Onboarding(null, () => {
    calls++;
    if (calls === 1) return new Promise((done) => { resolve = done; });
    if (calls === 2) return Promise.reject(new Error("Invalid JPEG"));
    if (calls === 3) return Promise.resolve({ jpeg: null, pdf: null, html: null });
    if (calls === 4) return Promise.resolve({ jpeg: "photo", pdf: null, html: null });
    return Promise.resolve({ jpeg: null, pdf: "resume", html: null });
  }, () => accepted++, () => {}, time.schedule);
  reachJpeg(flow, time);
  const pending = flow.choose();
  await flow.choose();
  assert.equal(calls, 1);
  resolve(null);
  await pending;
  assert.match(flow.error, /canceled/);
  await flow.choose();
  assert.match(flow.error, /Invalid JPEG/);
  await flow.choose();
  assert.match(flow.error, /No valid file/);
  assert.equal(flow.step, "jpeg");
  assert.equal(accepted, 0);
  await flow.choose();
  assert.equal(flow.step, "pdf");
  await flow.choose();
  assert.match(flow.error, /previously selected/);
  assert.equal(flow.step, "pdf");
  assert.equal(accepted, 1);
  assert.equal(time.count, 0);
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

test("intro motion is scoped to changed intro headings and respects reduced motion", async () => {
  const entry = await readFile(new URL("./main.ts", import.meta.url), "utf8");
  assert.match(entry, /matchMedia\("\(prefers-reduced-motion: reduce\)"\)/);
  assert.match(entry, /if \(changed\) \{\s*introAnimation\?\.cancel\(\);[\s\S]*?if \(\(step === "welcome" \|\| step === "overview"\) && !reducedMotion\.matches\) \{\s*introAnimation = onboardingTitle\.animate\(/);
  assert.match(entry, /opacity: 0\.65, transform: "translateY\(5px\)"/);
  assert.match(entry, /duration: 300, easing: "ease-out"/);
  assert.match(entry, /if \(reducedMotion\.matches\) introAnimation\?\.cancel\(\)/);
});

test("built markup has no manual onboarding navigation and uses native imports", async () => {
  const markup = await readFile(new URL("../dist/index.html", import.meta.url), "utf8");
  const entry = await readFile(new URL("./main.ts", import.meta.url), "utf8");
  for (const id of ["onboarding", "onboarding-title", "onboarding-art",
    "onboarding-error", "onboarding-no", "onboarding-yes", "onboarding-choose", "workspace-shell"]) {
    assert.ok(markup.includes(`id="${id}"`), id);
  }
  for (const id of ["onboarding-back", "onboarding-next"]) {
    assert.ok(!markup.includes(`id="${id}"`), id);
    assert.ok(!entry.includes(id), id);
  }
  assert.match(entry, /onboardingNo\.addEventListener\("click", \(\) => onboarding\?\.answer\(false\)\)/);
  assert.match(entry, /onboardingYes\.addEventListener\("click", \(\) => onboarding\?\.answer\(true\)\)/);
  assert.match(entry, /onboardingChoose\.addEventListener\("click", \(\) => \{ void onboarding\?\.choose\(\); \}\)/);
  assert.match(entry, /invoke<Snapshot \| null>\(importCommands\[slot\]\)/);
  assert.match(entry, /invoke<Snapshot \| null>\(importCommands\[source\]\)/);
  assert.match(entry, /jpeg: "import_image", pdf: "import_pdf", html: "import_html"/);
});

test("lesson artwork and progress are wired to the accepted source order", async () => {
  const markup = await readFile(new URL("../dist/index.html", import.meta.url), "utf8");
  const entry = await readFile(new URL("./main.ts", import.meta.url), "utf8");
  assert.match(markup, /id="onboarding-picker-art"[^>]*aria-hidden="true"/);
  assert.match(markup, /<ol aria-label="File selection progress">/);
  assert.match(markup, /<li><span>JPG<\/span>[\s\S]*?<li><span>PDF<\/span>[\s\S]*?<li><span>HTML<\/span>/);
  for (const id of ["photo-art", "pdf-art", "html-art"]) assert.ok(markup.includes(`id="${id}"`));
  assert.match(entry, /jpeg: "photo-art", pdf: "pdf-art", html: "html-art"/);
  assert.match(entry, /const accepted = sources.indexOf\(slot\)/);
  assert.match(entry, /index < accepted/);
  assert.match(entry, /setAttribute\("aria-current", "step"\)/);
});
