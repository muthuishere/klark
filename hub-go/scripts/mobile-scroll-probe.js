// Mobile scroll probe for the hub chat, run in the browser (body of an async function; returns a report).
// Opens a pane in a same-origin iframe at phone size (PROBE_W x PROBE_H, default 390x844, iPhone 15) so the
// page's mobile layout and media queries apply, then measures:
//   load:   time to first row, layout shift (CLS) and long tasks while the chat loads, programmatic scroll writes
//           (each one stops iOS momentum), whether it ends at the bottom;
//   scroll: a finger-like scroll up (40 px per frame from the bottom): how often the page pulls it back
//           (yanks), rows re-rendered per scroll event, and frame times.
const W = typeof PROBE_W === "number" ? PROBE_W : 390, H = typeof PROBE_H === "number" ? PROBE_H : 844;
const url = PROBE_URL;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// Animation frames pause in a background tab, so steps are timers; frame timing is not measured, counts are.
const frame = () => new Promise((r) => setTimeout(() => r(performance.now()), 30));
document.body.innerHTML = "";
const f = document.createElement("iframe");
f.style.cssText = "width:" + W + "px;height:" + H + "px;border:1px solid #888";
document.body.appendChild(f);
const t0 = performance.now();
f.src = url;
await new Promise((r) => (f.onload = r));
const w = f.contentWindow, d = f.contentDocument;
let cls = 0, longTasks = 0, longMs = 0;
try {
  new w.PerformanceObserver((l) => l.getEntries().forEach((e) => { if (!e.hadRecentInput) cls += e.value; })).observe({ type: "layout-shift", buffered: true });
  new w.PerformanceObserver((l) => l.getEntries().forEach((e) => { longTasks++; longMs += e.duration; })).observe({ type: "longtask", buffered: true });
} catch {}
// Count programmatic writes to scrollTop on the chat scroller.
let writes = 0, userScrolling = false, writesWhileUser = 0;
const proto = w.Element.prototype;
const desc = Object.getOwnPropertyDescriptor(proto, "scrollTop");
Object.defineProperty(proto, "scrollTop", { configurable: true, get() { return desc.get.call(this); },
  set(v) { if (this.classList && this.classList.contains("chat-scroll")) { writes++; if (userScrolling) writesWhileUser++; } desc.set.call(this, v); } });
// Count row re-renders: React replaces the rows' children; count mutations under .chat-col.
let mutations = 0;
let firstRow = 0;
for (let i = 0; i < 200; i++) { if (d.querySelector(".vrow")) { firstRow = performance.now() - t0; break; } await sleep(50); }
const sc = d.querySelector(".chat-scroll");
if (!sc) return { url, error: "no chat" };
new w.MutationObserver((m) => { mutations += m.length; }).observe(sc, { childList: true, subtree: true, characterData: true });
await sleep(2000);
const load = {
  firstRowMs: Math.round(firstRow), cls: +cls.toFixed(3), longTasks, longMs: Math.round(longMs),
  scrollWrites: writes, atBottom: Math.abs(sc.scrollHeight - sc.clientHeight - sc.scrollTop) < 4,
  rows: d.querySelectorAll(".vrow").length, scrollHeight: sc.scrollHeight, viewport: sc.clientHeight,
};
// Finger-like scroll up from the bottom.
writes = 0; mutations = 0; writesWhileUser = 0;
userScrolling = true;
let yanks = 0, scrollEvents = 0;
const onS = () => scrollEvents++;
sc.addEventListener("scroll", onS, { passive: true });
const times = [], syncMs = [];
let prev = await frame();
for (let i = 0; i < 40; i++) {
  const want = Math.max(0, sc.scrollTop - 40);
  desc.set.call(sc, want);
  // A background tab delivers no scroll events: send the one the browser would.
  sc.dispatchEvent(new w.Event("scroll"));
  const s0 = performance.now(); await new Promise((r) => setTimeout(r, 0)); syncMs.push(performance.now() - s0);
  const now = await frame();
  times.push(now - prev); prev = now;
  if (sc.scrollTop > want + 8) yanks++;
}
await sleep(400);
userScrolling = false;
sc.removeEventListener("scroll", onS);
times.sort((a, b) => a - b);
const scroll = {
  yanks, pageWritesDuringScroll: writesWhileUser, scrollEvents, domMutations: mutations,
  mutationsPerEvent: scrollEvents ? +(mutations / scrollEvents).toFixed(1) : 0,
  stepMsP50: +times[Math.floor(times.length / 2)].toFixed(1), stepMsP95: +times[Math.floor(times.length * 0.95)].toFixed(1),
  workMsP95: +(syncMs.sort((a, b) => a - b)[Math.floor(syncMs.length * 0.95)] || 0).toFixed(1),
  movedPx: Math.round(load.scrollHeight - load.viewport - sc.scrollTop),
};
Object.defineProperty(proto, "scrollTop", desc);
return { url, size: W + "x" + H, load, scroll };
