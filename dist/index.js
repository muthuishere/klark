import { forwardRef, useRef, useImperativeHandle, useEffect, useState, useCallback, createContext, useContext, useLayoutEffect, memo, useMemo, useId } from "react";
import { jsx, jsxs, Fragment } from "react/jsx-runtime";
function backoff(attempt, min = 1e3, max = 3e4) {
  return Math.min(max, min * 2 ** attempt);
}
function connectSSE(href, o) {
  const Ctor = o.EventSourceCtor ?? EventSource;
  let es = null;
  let timer;
  let attempt = 0;
  let opened = 0;
  let stopped = false;
  const open = () => {
    var _a;
    if (stopped) return;
    (_a = o.onState) == null ? void 0 : _a.call(o, "connecting");
    es = new Ctor(typeof href === "function" ? href() : href, { withCredentials: true });
    es.onopen = () => {
      var _a2, _b;
      attempt = 0;
      (_a2 = o.onState) == null ? void 0 : _a2.call(o, "open");
      if (++opened > 1) (_b = o.onResync) == null ? void 0 : _b.call(o);
    };
    for (const name of o.events) es.addEventListener(name, (e) => o.onEvent(name, e.data));
    es.onerror = () => {
      var _a2;
      es == null ? void 0 : es.close();
      es = null;
      if (stopped) return;
      (_a2 = o.onState) == null ? void 0 : _a2.call(o, "retrying");
      timer = setTimeout(open, backoff(attempt++, o.minDelay, o.maxDelay));
    };
  };
  open();
  return () => {
    var _a;
    stopped = true;
    clearTimeout(timer);
    es == null ? void 0 : es.close();
    (_a = o.onState) == null ? void 0 : _a.call(o, "closed");
  };
}
class TransportError extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}
const enc = encodeURIComponent;
const parse = (s2) => {
  try {
    return JSON.parse(s2);
  } catch {
    return null;
  }
};
function httpTransport(basePath = "/", o = {}) {
  const base = basePath.endsWith("/") ? basePath : basePath + "/";
  const pane = (m, a) => `${base}api/machines/${enc(m)}/panes/${enc(a)}`;
  async function req(path, init = {}) {
    var _a;
    const { json, ...rest } = init;
    const h = new Headers(rest.headers);
    h.set("Accept", "application/json");
    let body = rest.body;
    if (json !== void 0) {
      h.set("Content-Type", "application/json");
      body = JSON.stringify(json);
    }
    let res;
    try {
      res = await (o.fetch ?? fetch)(path, { credentials: "same-origin", ...rest, headers: h, body });
    } catch {
      throw new TransportError(0, "The hub did not answer.");
    }
    (_a = o.onStatus) == null ? void 0 : _a.call(o, res.status);
    if (res.status === 204) return void 0;
    const ct = res.headers.get("content-type") ?? "";
    const data = ct.includes("json") ? await res.json().catch(() => ({})) : await res.text().catch(() => "");
    if (!res.ok) {
      const msg = typeof data === "object" && data && "error" in data ? String(data.error) : `Error ${res.status}`;
      throw new TransportError(res.status, msg);
    }
    return data;
  }
  const t = {
    resumes: true,
    machines: () => req(`${base}api/machines`),
    tree: (m) => req(`${base}api/machines/${enc(m)}/tree`),
    feeds: (m) => req(`${base}api/machines/${enc(m)}/feeds`).then((r) => r.feeds ?? []),
    getChat: (m, a) => req(`${pane(m, a)}/chat`),
    events: (m, a, { frames, after }, h) => connectSSE(() => {
      const q = [frames ? "frames=1" : "", (after == null ? void 0 : after()) ? `after=${enc(after())}` : ""].filter(Boolean).join("&");
      return `${pane(m, a)}/events${q ? "?" + q : ""}`;
    }, {
      events: ["chat", "frame", "size", "offer"],
      EventSourceCtor: o.EventSource,
      onState: h.state,
      onResync: h.resync,
      onEvent: (name, data) => {
        var _a, _b, _c, _d;
        if (name === "chat") {
          const p = parse(data);
          if (p) (_a = h.chat) == null ? void 0 : _a.call(h, Array.isArray(p) ? { rows: p } : "rows" in p ? p : { rows: [p] });
        } else if (name === "frame") {
          const f = parse(data);
          (_b = h.frame) == null ? void 0 : _b.call(h, f && typeof f === "object" ? f : { data });
        } else if (name === "size") {
          const s2 = parse(data);
          if (s2) (_c = h.size) == null ? void 0 : _c.call(h, s2);
        } else if (name === "offer") {
          const of = parse(data);
          if (of) (_d = h.offer) == null ? void 0 : _d.call(h, of);
        }
      }
    }),
    input: (m, a, text) => req(`${pane(m, a)}/input`, { method: "POST", json: { text } }),
    keys: (m, a, keys) => req(`${pane(m, a)}/keys`, { method: "POST", json: { keys } }),
    send: async (m, a, text) => {
      await t.input(m, a, text);
      await t.keys(m, a, ["enter"]);
    },
    upload: (m, a, file) => {
      const fd = new FormData();
      fd.append("file", file, file.name);
      return req(`${pane(m, a)}/upload`, { method: "POST", body: fd });
    },
    fileUrl: (m, a, path, line) => `${base}m/${enc(m)}/f?path=${enc(path)}&pane=${enc(a)}${line ? "#L" + line : ""}`
  };
  return t;
}
const isRun = (k) => k === "tool_use" || k === "tool_result" || k === "thinking";
const make = (kind, items) => ({
  key: items[0].id,
  kind,
  items,
  // Changes only when the row's content does, so memoised rows skip re-rendering.
  stamp: `${items.length}:${items[items.length - 1].id}:${items.reduce((n, i) => {
    var _a, _b;
    return n + (((_a = i.html) == null ? void 0 : _a.length) ?? 0) + (((_b = i.text) == null ? void 0 : _b.length) ?? 0);
  }, 0)}`
});
function buildRows(items) {
  var _a;
  const rows = [];
  let run = [];
  const flush = () => {
    if (run.length) rows.push(make("tools", run));
    run = [];
  };
  const answers = /* @__PURE__ */ new Map();
  items.forEach((i, n) => {
    var _a2, _b;
    if (i.kind !== "tool_use" || !((_a2 = i.questions) == null ? void 0 : _a2.length)) return;
    const r = i.toolUseId ? items.find((x) => x.kind === "tool_result" && x.toolUseId === i.toolUseId) : ((_b = items[n + 1]) == null ? void 0 : _b.kind) === "tool_result" ? items[n + 1] : void 0;
    if (r) answers.set(i, r);
  });
  const paired = new Set(answers.values());
  for (let n = 0; n < items.length; n++) {
    const i = items[n];
    if (paired.has(i)) continue;
    if (i.kind === "tool_use" && ((_a = i.questions) == null ? void 0 : _a.length)) {
      flush();
      const r = answers.get(i);
      rows.push(make("ask", r ? [i, r] : [i]));
      continue;
    }
    if (isRun(i.kind)) {
      run.push(i);
      continue;
    }
    flush();
    if (i.kind === "command") {
      const next = items[n + 1];
      rows.push(make("block", next && next.kind === "output" ? [i, items[++n]] : [i]));
      continue;
    }
    if (i.kind === "output") {
      rows.push(make("block", [i]));
      continue;
    }
    if (!i.text && !i.html) continue;
    rows.push(make(i.role === "user" || i.kind === "user" ? "user" : "text", [i]));
  }
  flush();
  return rows;
}
function askAnswers(questions, result) {
  if (/^A\d+:/m.test(result)) {
    const found2 = questions.map(() => void 0);
    for (const part of result.split(/^(?=[AQ]\d+:)/m)) {
      const m = /^A(\d+):([\s\S]*)$/.exec(part);
      const a = m == null ? void 0 : m[2].split("\n").map((l) => l.trim()).filter(Boolean).join(", ").replace(/^\(recommended\)\s*/i, "");
      if (m && a && a !== "User Skipped") found2[Number(m[1]) - 1] = a;
    }
    return found2.slice(0, questions.length);
  }
  const found = questions.map((q) => {
    const at = result.indexOf(`"${q}"="`);
    if (at < 0) return void 0;
    const rest = result.slice(at + q.length + 4);
    const end = rest.search(/"(?=, "|\.|\s|$)/);
    return (end < 0 ? rest : rest.slice(0, end)) || void 0;
  });
  return found.some((a) => a !== void 0) ? found : null;
}
function mergeItems(cur, incoming) {
  if (!incoming.length) return cur;
  const at = new Map(cur.map((r, i) => [r.id, i]));
  const next = cur.slice();
  for (const r of incoming) {
    const i = at.get(r.id);
    if (i === void 0) {
      at.set(r.id, next.length);
      next.push(r);
    } else next[i] = r;
  }
  return next;
}
function pairCalls(items) {
  const list = [];
  for (const i of items) {
    if (i.kind === "tool_result") {
      let open = i.toolUseId ? list.findLastIndex((c) => {
        var _a;
        return c.kind === "tool" && ((_a = c.use) == null ? void 0 : _a.toolUseId) === i.toolUseId && !c.result;
      }) : -1;
      if (open < 0) open = list.findLastIndex((c) => c.kind === "tool" && c.use && !c.result);
      if (open >= 0) list[open] = { ...list[open], result: i };
      else list.push({ key: i.id, kind: "tool", result: i });
    } else if (i.kind === "thinking") list.push({ key: i.id, kind: "thinking", use: i });
    else list.push({ key: i.id, kind: "tool", use: i });
  }
  return list;
}
function verb(tool) {
  switch (tool) {
    case "Read":
    case "NotebookRead":
      return ["Read", "file"];
    case "Edit":
    case "MultiEdit":
    case "str_replace":
    case "NotebookEdit":
      return ["Edited", "file"];
    case "Write":
      return ["Wrote", "file"];
    case "Bash":
    case "BashOutput":
    case "shell":
    case "exec":
      return ["Ran", "command"];
    case "Grep":
    case "Glob":
    case "search":
      return ["Searched", "pattern"];
    case "WebSearch":
      return ["Searched the web", "query"];
    case "WebFetch":
      return ["Fetched", "page"];
    case "Task":
    case "Agent":
      return ["Ran", "agent"];
    case "TodoWrite":
      return ["Updated", "todo list"];
    default:
      return [tool, "call"];
  }
}
const OP_VERB = {
  run: ["Ran", "command"],
  read: ["Read", "file"],
  edit: ["Edited", "file"],
  write: ["Wrote", "file"],
  search: ["Searched", "pattern"],
  fetch: ["Fetched", "page"],
  todo: ["Updated todos", "call"],
  agent: ["Ran", "agent"]
};
const callName = (c) => {
  var _a, _b;
  return ((_a = c.use) == null ? void 0 : _a.tool) ?? ((_b = c.result) == null ? void 0 : _b.tool) ?? "Tool";
};
function callVerb(c) {
  var _a, _b;
  const op = (_a = c.use) == null ? void 0 : _a.op;
  if (op && op !== "other" && OP_VERB[op]) return OP_VERB[op];
  if (op === "other") return [((_b = c.use) == null ? void 0 : _b.label) || callName(c), "call"];
  return verb(callName(c));
}
function opIcon(op) {
  switch (op) {
    case "run":
      return "$";
    case "read":
      return "◉";
    case "edit":
    case "write":
      return "✎";
    case "search":
      return "⌕";
    case "fetch":
      return "↗";
    case "todo":
      return "☰";
    case "agent":
      return "◆";
    default:
      return "•";
  }
}
function formatGroups(groups, thinking) {
  const parts = [...groups.values()].map(({ v, n, count }) => {
    if (v === n || n === "call") return count === 1 ? v : `${v} ×${count}`;
    const plural = n.endsWith("y") ? n.slice(0, -1) + "ies" : n + "s";
    return `${v} ${count} ${count === 1 ? n : plural}`;
  });
  if (thinking > 0) parts.push("thought");
  return parts.join(" · ");
}
function groupPhrase(calls) {
  var _a;
  const groups = /* @__PURE__ */ new Map();
  const files = /* @__PURE__ */ new Map();
  let thinking = 0;
  for (const c of calls) {
    if (c.kind === "thinking") {
      thinking++;
      continue;
    }
    const [v, n] = callVerb(c);
    const k = v + "|" + n;
    const g = groups.get(k) ?? { v, n, count: 0 };
    groups.set(k, g);
    const d = (_a = c.use) == null ? void 0 : _a.diff;
    if (d == null ? void 0 : d.files.length) {
      const s2 = files.get(k) ?? /* @__PURE__ */ new Set();
      d.files.forEach((f) => s2.add(f.path));
      files.set(k, s2);
      g.count = s2.size;
    } else g.count++;
  }
  return formatGroups(groups, thinking);
}
function diffTotals(calls) {
  var _a, _b;
  let added = 0, removed = 0;
  for (const c of calls) for (const f of ((_b = (_a = c.use) == null ? void 0 : _a.diff) == null ? void 0 : _b.files) ?? []) {
    added += f.added;
    removed += f.removed;
  }
  return { added, removed };
}
function relPath(p, cwd) {
  if (cwd && p.startsWith(cwd.replace(/\/$/, "") + "/")) return p.slice(cwd.replace(/\/$/, "").length + 1);
  return p;
}
function toolIcon(tool) {
  switch (verb(tool)[0]) {
    case "Ran":
      return tool === "Task" || tool === "Agent" ? "◆" : "$";
    case "Read":
      return "◉";
    case "Edited":
    case "Wrote":
      return "✎";
    case "Searched":
    case "Searched the web":
      return "⌕";
    case "Fetched":
      return "↗";
    case "Updated":
      return "☰";
    default:
      return "•";
  }
}
function phrase(tools, thinking) {
  const groups = /* @__PURE__ */ new Map();
  for (const t of tools) {
    const [v, n] = verb(t);
    const k = v + "|" + n;
    const g = groups.get(k) ?? { v, n, count: 0 };
    g.count++;
    groups.set(k, g);
  }
  const parts = [...groups.values()].map(({ v, n, count }) => {
    if (v === n || n === "call") return count === 1 ? v : `${v} ×${count}`;
    const plural = n.endsWith("y") ? n.slice(0, -1) + "ies" : n + "s";
    return `${v} ${count} ${count === 1 ? n : plural}`;
  });
  if (thinking > 0) parts.push("thought");
  return parts.join(" · ");
}
function offsets(count, heights, key, estimate) {
  const out = new Array(count + 1);
  out[0] = 0;
  for (let i = 0; i < count; i++) {
    const h = typeof heights === "function" ? heights(i) : heights.get(key(i)) ?? estimate;
    out[i + 1] = out[i] + h;
  }
  return out;
}
function computeWindow(offs, scrollTop, viewport, overscan) {
  const count = offs.length - 1;
  const total = offs[count] ?? 0;
  if (count <= 0) return { start: 0, end: 0, padTop: 0, padBottom: 0, total };
  const lo = Math.max(0, scrollTop - overscan);
  const hi = scrollTop + viewport + overscan;
  const find = (y) => {
    let a = 0, b = count;
    while (a < b) {
      const m = a + b >> 1;
      if (offs[m + 1] > y) b = m;
      else a = m + 1;
    }
    return a;
  };
  const start = Math.min(find(lo), count - 1);
  let end = find(hi) + 1;
  end = Math.min(count, Math.max(end, start + 1));
  return { start, end, padTop: offs[start], padBottom: total - offs[end], total };
}
function atBottom(scrollTop, viewport, total, slack = 80) {
  return total - (scrollTop + viewport) <= slack;
}
const paneId = (p) => p.pane_id;
const paneCwd = (p) => p.foreground_cwd || p.cwd || "";
const paneAgent = (p) => p.display_agent || p.agent || "";
const paneStatus = (p) => p.agent_status && p.agent_status !== "unknown" ? p.agent_status : "";
const isAgent = (p) => paneAgent(p).length > 0 || paneStatus(p) !== "";
function agentKey(agent) {
  const a = agent.toLowerCase();
  return a.includes("claude") ? "claude" : a.includes("devin") ? "devin" : a.includes("codex") ? "codex" : a.includes("opencode") ? "opencode" : /\bagy\b/.test(a) || a.includes("antigravity") ? "agy" : /\bkarya\b/.test(a) ? "karya" : a === "" ? "shell" : "other";
}
function agentIcon(agent) {
  switch (agentKey(agent)) {
    case "claude":
      return "✻";
    case "devin":
      return "◆";
    case "codex":
      return "◎";
    case "opencode":
      return "◇";
    case "agy":
      return "✦";
    case "karya":
      return "▣";
    case "shell":
      return "$";
    default:
      return agent ? agent[0].toUpperCase() : "•";
  }
}
const AGENT_KINDS = [
  { kind: "claude", label: "Claude", icon: "✻" },
  { kind: "codex", label: "Codex", icon: "◎" },
  { kind: "opencode", label: "OpenCode", icon: "◇" },
  { kind: "agy", label: "agy", icon: "✦" },
  { kind: "karya", label: "Karya", icon: "▣" },
  { kind: "devin", label: "Devin", icon: "◆" },
  { kind: "other", label: "Other", icon: "•" },
  { kind: "shell", label: "Shell", icon: "$" }
];
function agentKind(p) {
  const k = agentKey(paneAgent(p));
  return k === "shell" && isAgent(p) ? "other" : k;
}
function parseKinds(raw) {
  const saved = (raw ?? "").split("\n");
  return new Set(AGENT_KINDS.map((k) => k.kind).filter((k) => saved.includes(k)));
}
const ofKind = (p, kinds) => !(kinds == null ? void 0 : kinds.size) || kinds.has(agentKind(p));
function folderName(cwd) {
  const s2 = (cwd ?? "").trim().replace(/\/+$/, "");
  if (s2 === "" || s2 === "~" || /^\/(Users|home)\/[^/]+$/.test(s2)) return "~";
  return s2.slice(s2.lastIndexOf("/") + 1);
}
function displayName(p) {
  const title = (p.label || p.title || p.terminal_title_stripped || p.pane_id || "").replace(/^[✳✻✽✶·*⠂⠐ ]+/, "").replace(/^⚑ \d+ needs? you(?: · |$)/, "").replace(/^Antigravity CLI(?: · |$)/, "").replace(/^(?:\S )?Karya · (?=.)/, "");
  const agent = paneAgent(p);
  const cwd = paneCwd(p);
  const raw = title === "" || title === p.pane_id || /^w?\d+[:/]p?\d+$/.test(title) || title.toLowerCase() === agent.toLowerCase() || title === cwd || ["zsh", "bash", "sh", "fish"].includes(title) || /^(?:[\w.-]+@[\w.-]+:)?(?:~|\.{0,2})?\//.test(title);
  if (!raw) return title;
  const folder = cwd.replace(/\/+$/, "") ? cwd.replace(/\/+$/, "").split("/").pop() ?? "" : "";
  if (agent) return folder ? `${agent} · ${folder}` : agent;
  return folder || title || p.pane_id;
}
function workspaceLabel(t, id) {
  var _a;
  const w = (_a = t == null ? void 0 : t.workspaces) == null ? void 0 : _a.find((x) => x.workspace_id === id);
  return w ? w.label || `workspace ${w.number ?? ""}`.trim() : id ?? "";
}
const statusRank = (s2) => s2 === "blocked" ? 3 : s2 === "working" ? 2 : s2 === "idle" ? 1 : 0;
function matches(r, words) {
  if (!words.length) return true;
  const p = r.pane;
  const hay = `${r.machineName} ${r.session} ${displayName(p)} ${p.title ?? ""} ${paneAgent(p)} ${paneStatus(p)} ${paneCwd(p)} ${folderName(paneCwd(p))} ${p.pane_id}`.toLowerCase();
  return words.every((w) => hay.includes(w.toLowerCase()));
}
function matchScore(text, word, fuzzy = true) {
  const t = text.toLowerCase(), w = word.toLowerCase();
  if (!w || !t) return 0;
  if (t === w) return 1e3;
  if (t.startsWith(w)) return 800;
  const at = t.indexOf(w);
  if (at > 0) return /[\s/_.:-]/.test(t[at - 1]) ? 700 : 500;
  if (!fuzzy || w.length < 3) return 0;
  let j = 0, gaps = 0, last = -1;
  for (let k = 0; k < t.length && j < w.length; k++) if (t[k] === w[j]) {
    if (last >= 0 && k > last + 1) gaps++;
    last = k;
    j++;
  }
  return j === w.length ? Math.max(100, 300 - gaps * 40 - (t.length - w.length)) : 0;
}
function fields(r) {
  const p = r.pane;
  return [
    [displayName(p), 1, true],
    [folderName(paneCwd(p)), 0.9, true],
    [paneAgent(p), 0.6, false],
    [r.workspace ?? "", 0.7, true],
    [r.branch ?? "", 0.5, false],
    [r.session, 0.5, false],
    [r.machineName, 0.5, false],
    [paneStatus(p), 0.4, false],
    [p.title ?? "", 0.4, false],
    [paneCwd(p), 0.3, false],
    [p.pane_id, 0.2, false]
  ];
}
function rowScore(r, words) {
  if (!words.length) return 1;
  const fs = fields(r);
  const per = words.map((w) => Math.max(0, ...fs.map(([t, k, fz]) => matchScore(t, w, fz) * k)));
  if (per.some((x) => x === 0)) return 0;
  return Math.min(...per) + per.reduce((a, b) => a + b, 0) / (per.length * 100);
}
function highlight(text, words) {
  const lower = text.toLowerCase();
  const on = new Array(text.length).fill(false);
  for (const w of words.map((x) => x.toLowerCase()).filter(Boolean)) {
    for (let at = lower.indexOf(w); at >= 0; at = lower.indexOf(w, at + w.length)) for (let k = at; k < at + w.length; k++) on[k] = true;
  }
  const out = [];
  for (let k = 0; k < text.length; k++) {
    if (out.length && out[out.length - 1].hit === on[k]) out[out.length - 1].text += text[k];
    else out.push({ text: text[k], hit: on[k] });
  }
  return out;
}
const recentKey = (machine, pane) => `${machine}/${pane}`;
const RECENT_MAX = 40;
function parseRecent(raw) {
  const out = {};
  for (const line of (raw ?? "").split("\n")) {
    const [k, t] = line.split("	");
    if (k && Number(t) > 0) out[k] = Number(t);
  }
  return out;
}
function touchRecent(prev, machine, pane, now = Date.now()) {
  const all = { ...prev, [recentKey(machine, pane)]: now };
  return Object.fromEntries(Object.entries(all).sort((a, b) => b[1] - a[1]).slice(0, RECENT_MAX));
}
const serializeRecent = (r) => Object.entries(r).map(([k, t]) => `${k}	${t}`).join("\n");
function groupRows(rows, filter, showAll, kinds) {
  const words = filter.split(/\s+/).filter(Boolean);
  const scored = rows.filter((r) => (showAll || isAgent(r.pane)) && ofKind(r.pane, kinds)).map((r) => ({ r, s: rowScore(r, words) })).filter((x) => x.s > 0);
  const by = /* @__PURE__ */ new Map();
  for (const x of scored) {
    const k = folderName(paneCwd(x.r.pane));
    by.set(k, [...by.get(k) ?? [], x]);
  }
  const rowOrder = (a, b) => b.s - a.s;
  const groups = [...by.entries()].map(([key, xs]) => {
    const sorted = xs.slice().sort(rowOrder);
    return { key, name: key, path: paneCwd(sorted[0].r.pane), rows: sorted.map((x) => x.r), best: sorted[0].s };
  });
  groups.sort((a, b) => b.best - a.best);
  return groups.map(({ key, name, path, rows: rows2 }) => ({ key, name, path, rows: rows2 }));
}
const hasHierarchy = (t) => {
  var _a;
  return !!((_a = t == null ? void 0 : t.workspaces) == null ? void 0 : _a.some((w) => w.session !== void 0 || w.worktree_of !== void 0));
};
function plainWorkspaceLabel(label, session, number) {
  const l = (label ?? "").trim();
  const cut = l.startsWith(session + " · ") ? l.slice(session.length + 3) : l;
  return cut || `workspace ${number ?? ""}`.trim();
}
const better = (a, b) => b.best - a.best;
function buildHierarchy(items, filter, showAll, kinds) {
  const words = filter.split(/\s+/).filter(Boolean);
  const rowStat = (_r, s2) => ({ best: s2 });
  const stats = /* @__PURE__ */ new Map();
  const merge = (xs, _name) => ({ best: Math.max(0, ...xs.map((x) => x.best)) });
  const machines = [];
  for (const { machine, tree } of items) {
    if (!machine.online || !hasHierarchy(tree)) continue;
    const wss = (tree == null ? void 0 : tree.workspaces) ?? [];
    const nodes = /* @__PURE__ */ new Map();
    for (const w of wss) {
      const session = w.session ?? "default";
      nodes.set(w.workspace_id, {
        id: w.workspace_id,
        label: plainWorkspaceLabel(w.label, session, w.number),
        branch: w.branch,
        ahead: w.ahead,
        behind: w.behind,
        linked: !!w.worktree_of,
        rows: [],
        trees: [],
        count: 0,
        session,
        parent: w.worktree_of
      });
    }
    for (const pane of (tree == null ? void 0 : tree.panes) ?? []) {
      if (!showAll && !isAgent(pane) || !ofKind(pane, kinds)) continue;
      const n = nodes.get(pane.workspace_id ?? "");
      if (!n) continue;
      const row = { machineId: machine.id, machineName: machine.name, pane, session: n.session, workspace: n.label, branch: n.branch };
      const sc = rowScore(row, words);
      if (sc > 0) {
        n.rows.push(row);
        stats.set(row, rowStat(row, sc));
      }
    }
    const byRow = (a, b) => better(stats.get(a), stats.get(b));
    const tops = /* @__PURE__ */ new Map();
    for (const n of nodes.values()) {
      const parent = n.parent ? nodes.get(n.parent) : void 0;
      if (parent && parent.session === n.session && parent !== n) parent.trees.push(n);
      else tops.set(n.session, [...tops.get(n.session) ?? [], n]);
    }
    const stat = (n) => {
      n.rows.sort(byRow);
      n.trees = n.trees.filter((t) => t.rows.length > 0);
      const st = merge([...n.rows.map((r) => stats.get(r)), ...n.trees.map((t) => stats.get(t))], n.label);
      n.trees.sort((a, b) => better(stats.get(a), stats.get(b)));
      n.count = n.rows.length + n.trees.reduce((a, t) => a + t.count, 0);
      stats.set(n, st);
      return st;
    };
    for (const n of nodes.values()) if (n.trees.length === 0) stat(n);
    for (const n of nodes.values()) if (n.trees.length > 0) stat(n);
    const sessions = [];
    for (const [name, list] of tops) {
      const live = list.filter((n) => n.count > 0);
      if (live.length === 0) continue;
      live.sort((a, b) => better(stats.get(a), stats.get(b)));
      const node = { key: `${machine.id}/${name}`, name, workspaces: live, count: live.reduce((a, n) => a + n.count, 0) };
      stats.set(node, merge(live.map((n) => stats.get(n))));
      sessions.push(node);
    }
    if (sessions.length === 0) continue;
    sessions.sort((a, b) => better(stats.get(a), stats.get(b)));
    const mn = { id: machine.id, name: machine.name || machine.id, sessions, count: sessions.reduce((a, s2) => a + s2.count, 0) };
    stats.set(mn, merge(sessions.map((s2) => stats.get(s2)), mn.name));
    machines.push(mn);
  }
  machines.sort((a, b) => better(stats.get(a), stats.get(b)));
  const flat = [];
  const walk = (n) => {
    flat.push(...n.rows);
    n.trees.forEach(walk);
  };
  for (const m of machines) for (const s2 of m.sessions) s2.workspaces.forEach(walk);
  return { machines, flat };
}
function machineNote({ machine, tree, loading, error }, showAll = false) {
  const name = machine.name || machine.id;
  const panes = (tree == null ? void 0 : tree.panes) ?? [];
  const shown = panes.filter((p) => showAll || isAgent(p)).length;
  if (shown > 0) return error ? `${name} is not answering. This list may be out of date.` : void 0;
  if (loading) return `Loading the agents on ${name}…`;
  if (error) return `${name} is linked but has not sent its agents yet. Trying again…`;
  if (tree == null ? void 0 : tree.error) return `No klark session is answering on ${name}. Start klark there.`;
  const others = panes.length;
  return others > 0 ? `No agents are running on ${name}. Turn on "Show all panes" to see its ${others} other pane${others === 1 ? "" : "s"}.` : `No agents are running on ${name}.`;
}
function webStorage(area, prefix = "") {
  const a = area ?? (() => localStorage);
  return {
    get(key) {
      try {
        return a().getItem(prefix + key);
      } catch {
        return null;
      }
    },
    set(key, value) {
      try {
        if (value === null || value === "") a().removeItem(prefix + key);
        else a().setItem(prefix + key, value);
      } catch {
      }
    }
  };
}
function memoryStorage() {
  const m = /* @__PURE__ */ new Map();
  return { get: (k) => m.get(k) ?? null, set: (k, v) => {
    if (v === null || v === "") m.delete(k);
    else m.set(k, v);
  } };
}
const defaultStorage = webStorage();
const CHAT_CACHE_MAX = 20;
let caches = /* @__PURE__ */ new WeakMap();
const peekChat = (t, key) => {
  var _a;
  return (_a = caches.get(t)) == null ? void 0 : _a.get(key);
};
function putChat(t, key, c) {
  let m = caches.get(t);
  if (!m) caches.set(t, m = /* @__PURE__ */ new Map());
  m.delete(key);
  m.set(key, c);
  if (m.size > CHAT_CACHE_MAX) m.delete(m.keys().next().value);
}
function clearChatCache() {
  caches = /* @__PURE__ */ new WeakMap();
}
const MIN_SCALE = 0.55;
function decodeBase64(b64) {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}
const Terminal = forwardRef(function Terminal2({ cols, rows, visible, theme, fontSize = 13 }, ref) {
  const wrap = useRef(null);
  const sizer = useRef(null);
  const inner = useRef(null);
  const term = useRef(null);
  const queue = useRef([]);
  const geom = useRef({ cols, rows });
  geom.current = { cols, rows };
  const scale = () => {
    var _a;
    const screen = (_a = inner.current) == null ? void 0 : _a.querySelector(".xterm-screen");
    const w = wrap.current, sz = sizer.current, inn = inner.current;
    if (!screen || !w || !sz || !inn || !w.clientWidth) return;
    const sw = screen.offsetWidth, sh = screen.offsetHeight;
    if (!sw || !sh) return;
    const s2 = Math.max(MIN_SCALE, Math.min(1, (w.clientWidth - 2) / sw));
    inn.style.transform = `scale(${s2})`;
    sz.style.width = `${Math.ceil(sw * s2)}px`;
    sz.style.height = `${Math.ceil(sh * s2)}px`;
  };
  const run = (f) => {
    if (term.current) f();
    else queue.current.push(f);
  };
  useImperativeHandle(ref, () => ({
    write: (b) => run(() => {
      var _a;
      return (_a = term.current) == null ? void 0 : _a.write(b);
    }),
    reset: (b) => run(() => {
      var _a, _b;
      (_a = term.current) == null ? void 0 : _a.reset();
      (_b = term.current) == null ? void 0 : _b.write(b);
    }),
    resize: (c, r) => run(() => {
      if (term.current && (term.current.cols !== c || term.current.rows !== r)) {
        term.current.resize(c, r);
        requestAnimationFrame(scale);
      }
    })
  }));
  useEffect(() => {
    if (!visible || term.current) return;
    let dead = false;
    (async () => {
      const [{ Terminal: XTerm }, { Unicode11Addon }] = await Promise.all([import("@xterm/xterm"), import("@xterm/addon-unicode11"), import("@xterm/xterm/css/xterm.css")]);
      if (dead || !inner.current) return;
      const t = new XTerm({
        cols: geom.current.cols,
        rows: geom.current.rows,
        convertEol: false,
        disableStdin: true,
        allowProposedApi: true,
        fontFamily: "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
        fontSize,
        scrollback: 5e3,
        theme: theme ?? { background: "#0d1117", foreground: "#e6edf3", cursor: "#e6edf3", selectionBackground: "#264f78" }
      });
      t.loadAddon(new Unicode11Addon());
      t.unicode.activeVersion = "11";
      t.open(inner.current);
      term.current = t;
      queue.current.splice(0).forEach((f) => f());
      requestAnimationFrame(scale);
    })();
    return () => {
      dead = true;
    };
  }, [visible]);
  useEffect(() => {
    const w = wrap.current;
    if (!w || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(scale);
    ro.observe(w);
    return () => ro.disconnect();
  }, []);
  useEffect(() => () => {
    var _a;
    (_a = term.current) == null ? void 0 : _a.dispose();
    term.current = null;
  }, []);
  useEffect(() => {
    if (visible) requestAnimationFrame(scale);
  }, [visible]);
  return /* @__PURE__ */ jsx("div", { className: "terminal-view", style: { display: visible ? void 0 : "none" }, "aria-label": "Terminal", children: /* @__PURE__ */ jsx("div", { className: "term-wrap", ref: wrap, children: /* @__PURE__ */ jsx("div", { className: "term-sizer", ref: sizer, children: /* @__PURE__ */ jsx("div", { className: "term-inner", ref: inner }) }) }) });
});
const STREAM_WAIT_MS = 1500;
function useChat(transport, machine, agent, frames = false, term) {
  const key = machine + "\n" + agent;
  const initial = () => {
    const c = transport.resumes ? peekChat(transport, key) : void 0;
    return { key, items: (c == null ? void 0 : c.items) ?? [], offers: (c == null ? void 0 : c.offers) ?? [], source: (c == null ? void 0 : c.source) ?? "", loading: !c, error: null, blocked: null };
  };
  const [held, setHeld] = useState(initial);
  const state = held.key === key ? held : initial();
  const [live, setLive] = useState("connecting");
  const shown = useRef();
  const [size, setSize] = useState({ cols: 120, rows: 40 });
  const current = useRef(key);
  current.current = key;
  const update = useCallback((f) => setHeld((s2) => {
    if (current.current !== key) return s2;
    const base = s2.key === key ? s2 : { key, items: [], offers: [], source: "", loading: true, error: null, blocked: null };
    return { ...base, ...f(base) };
  }), [key]);
  useEffect(() => {
    if (transport.resumes && held.key === key && !held.loading && !held.error) putChat(transport, key, { items: held.items, offers: held.offers, source: held.source });
  }, [transport, held, key]);
  const fetchChat = useCallback((whole) => transport.getChat(machine, agent).then((p) => {
    if (transport.resumes && !peekChat(transport, key)) putChat(transport, key, { items: p.rows ?? [], offers: p.offers ?? [], source: p.source ?? "" });
    update((s2) => {
      var _a;
      return {
        blocked: p.blocked ?? null,
        items: s2.items.length && !(whole && (((_a = p.rows) == null ? void 0 : _a.length) || p.source)) ? mergeItems(s2.items, p.rows ?? []) : p.rows ?? [],
        offers: p.offers ?? [],
        source: p.source ?? "",
        error: null,
        loading: false
      };
    });
  }).catch((e) => update(() => ({ error: e.message, loading: false }))), [transport, machine, agent, key, update]);
  const load = useCallback(() => fetchChat(false), [fetchChat]);
  useEffect(() => {
    var _a;
    const cached = transport.resumes ? peekChat(transport, key) : void 0;
    const same = ((_a = shown.current) == null ? void 0 : _a.transport) === transport && shown.current.key === key;
    shown.current = { transport, key };
    let dead = false;
    let close;
    let fallback;
    let first = true;
    if (!same) setHeld(initial());
    const after = () => {
      var _a2;
      const c = peekChat(transport, key);
      return (c == null ? void 0 : c.source) === "jsonl" ? (_a2 = c.items[c.items.length - 1]) == null ? void 0 : _a2.id : void 0;
    };
    const open = () => {
      if (dead) return;
      close = transport.events(machine, agent, transport.resumes ? { frames, after } : { frames }, {
        state: (s2) => {
          if (s2 === "connecting") first = true;
          setLive(s2);
        },
        resync: () => {
          if (!transport.resumes) void load();
        },
        chat: (p) => {
          var _a2;
          clearTimeout(fallback);
          const whole = transport.resumes === true && first && p.replace === true && (!!((_a2 = p.rows) == null ? void 0 : _a2.length) || !!p.source);
          first = false;
          update((s2) => {
            var _a3, _b;
            return {
              blocked: p.blocked ?? null,
              // Screen rows and log rows never share ids: when the agent's log appears (or goes), its rows replace the others.
              items: whole || p.replace && !!((_a3 = p.rows) == null ? void 0 : _a3.length) && !!p.source && !!s2.source && p.source !== s2.source ? p.rows ?? [] : mergeItems(s2.items, p.rows ?? []),
              source: p.source ?? s2.source,
              loading: false,
              error: p.error && !((_b = p.rows) == null ? void 0 : _b.length) && !s2.items.length ? p.error : null
            };
          });
        },
        frame: (f) => {
          var _a2, _b;
          const b = decodeBase64(f.data);
          if (f.reset) (_a2 = term == null ? void 0 : term.current) == null ? void 0 : _a2.reset(b);
          else (_b = term == null ? void 0 : term.current) == null ? void 0 : _b.write(b);
        },
        size: (s2) => {
          var _a2;
          setSize(s2);
          (_a2 = term == null ? void 0 : term.current) == null ? void 0 : _a2.resize(s2.cols, s2.rows);
        },
        offer: (o) => update((s2) => ({ offers: s2.offers.some((x) => x.id === o.id) ? s2.offers : [...s2.offers, o] }))
      });
    };
    if (same) open();
    else if (!transport.resumes || frames && !cached) {
      void load();
      open();
    } else if (cached) {
      open();
      fallback = setTimeout(() => void fetchChat(true), STREAM_WAIT_MS);
    } else void fetchChat(false).then(open);
    return () => {
      dead = true;
      clearTimeout(fallback);
      close == null ? void 0 : close();
    };
  }, [transport, machine, agent, key, frames, load, fetchChat, term, update]);
  return { items: state.items, offers: state.offers, loading: state.loading, error: state.error, blocked: state.blocked, source: state.source, live, size, reload: load };
}
const OpenCtx = createContext({ has: () => false, set: () => {
} });
const FileHrefCtx = createContext(null);
const CwdCtx = createContext(void 0);
function Details({ k, defaultOpen, className, children }) {
  const o = useContext(OpenCtx);
  const open = o.has("x:" + k) ? o.has(k) : !!defaultOpen;
  return /* @__PURE__ */ jsx("details", { className, open, onToggle: (e) => {
    const v = e.currentTarget.open;
    if (v !== open) {
      o.set("x:" + k, true);
      o.set(k, v);
    }
  }, children: children(open) });
}
const fmt$1 = (t) => t ? new Date(t).toLocaleString() : void 0;
function Capped({ id, max, children }) {
  const o = useContext(OpenCtx);
  const ref = useRef(null);
  const [over, setOver] = useState(false);
  const [, bump] = useState(0);
  const full = o.has("m:" + id);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el) setOver(el.scrollHeight > max + 6);
  });
  return /* @__PURE__ */ jsxs("div", { className: "capwrap", children: [
    /* @__PURE__ */ jsx("div", { ref, className: "capped" + (full ? " full" : over ? " fade" : ""), style: full ? void 0 : { maxHeight: max }, children }),
    (over || full) && /* @__PURE__ */ jsx("button", { type: "button", className: "more", onClick: () => {
      o.set("m:" + id, !full);
      bump((n) => n + 1);
    }, children: full ? "Show less" : "Show all" })
  ] });
}
function PathText({ p, cls = "arg", link }) {
  const cwd = useContext(CwdCtx);
  const fileHref = useContext(FileHrefCtx);
  const shown = relPath(p, cwd);
  if (link && fileHref && p.startsWith("/")) return /* @__PURE__ */ jsx("a", { className: cls + " fpath", href: fileHref(p), title: p, children: shown });
  return /* @__PURE__ */ jsx("span", { className: cls, title: p, children: shown });
}
const KIND = { created: "new", modified: "edit", deleted: "deleted", moved: "moved" };
function DiffFileView({ f, id }) {
  var _a;
  const cwd = useContext(CwdCtx);
  return /* @__PURE__ */ jsxs("div", { className: "dfile", children: [
    /* @__PURE__ */ jsxs("div", { className: "df-head", children: [
      /* @__PURE__ */ jsx("span", { className: "df-kind " + f.kind, children: KIND[f.kind] ?? f.kind }),
      /* @__PURE__ */ jsxs("span", { className: "df-path", title: f.path, children: [
        f.from ? relPath(f.from, cwd) + " → " : "",
        relPath(f.path, cwd)
      ] }),
      /* @__PURE__ */ jsxs("span", { className: "df-stat", children: [
        /* @__PURE__ */ jsxs("span", { className: "add", children: [
          "+",
          f.added
        ] }),
        " ",
        /* @__PURE__ */ jsxs("span", { className: "del", children: [
          "−",
          f.removed
        ] })
      ] })
    ] }),
    !!((_a = f.lines) == null ? void 0 : _a.length) && /* @__PURE__ */ jsx(Capped, { id, max: 420, children: /* @__PURE__ */ jsxs("div", { className: "dlines", role: "table", children: [
      f.lines.map((l, i) => {
        const t = l[0], body = l.slice(1);
        if (t === "@") return /* @__PURE__ */ jsxs("div", { className: "dl hunk", children: [
          /* @__PURE__ */ jsx("span", { className: "g", children: "⋯" }),
          /* @__PURE__ */ jsx("span", { className: "c", children: body })
        ] }, i);
        return /* @__PURE__ */ jsxs("div", { className: "dl " + (t === "+" ? "add" : t === "-" ? "del" : "ctx"), children: [
          /* @__PURE__ */ jsx("span", { className: "g", children: t === "+" ? "+" : t === "-" ? "−" : "" }),
          /* @__PURE__ */ jsx("span", { className: "c", children: body || " " })
        ] }, i);
      }),
      !!f.more && /* @__PURE__ */ jsxs("div", { className: "dl hunk", children: [
        /* @__PURE__ */ jsx("span", { className: "g", children: "⋯" }),
        /* @__PURE__ */ jsxs("span", { className: "c", children: [
          f.more,
          " more lines"
        ] })
      ] })
    ] }) })
  ] });
}
function DiffView({ diff, id }) {
  return /* @__PURE__ */ jsxs("div", { className: "diff", children: [
    diff.truncated && /* @__PURE__ */ jsx("div", { className: "note warn", children: "Truncated: the machine cut this change short, so what is shown may be incomplete." }),
    diff.files.map((f, i) => /* @__PURE__ */ jsx(DiffFileView, { f, id: id + ":" + i }, i)),
    !!diff.more && /* @__PURE__ */ jsxs("div", { className: "note", children: [
      diff.more,
      " more files not shown"
    ] })
  ] });
}
function TodoList({ todos }) {
  return /* @__PURE__ */ jsx("ul", { className: "todos", children: todos.map((t, i) => /* @__PURE__ */ jsxs("li", { className: "td " + t.status, children: [
    /* @__PURE__ */ jsx("span", { className: "box", "aria-hidden": "true", children: t.status === "completed" ? "☑" : t.status === "in_progress" ? "▣" : "☐" }),
    /* @__PURE__ */ jsx("span", { className: "txt", children: t.content })
  ] }, i)) });
}
function KV({ args }) {
  return /* @__PURE__ */ jsx("dl", { className: "kv", children: args.map((a, i) => /* @__PURE__ */ jsxs("div", { className: "kvr", children: [
    /* @__PURE__ */ jsx("dt", { children: a.k }),
    /* @__PURE__ */ jsx("dd", { children: a.v })
  ] }, i)) });
}
const stateOf = (c) => {
  var _a;
  const failed = ((_a = c.result) == null ? void 0 : _a.ok) === false;
  return !c.result ? /* @__PURE__ */ jsx("span", { className: "state", children: "…" }) : failed ? /* @__PURE__ */ jsx("span", { className: "state bad", "aria-label": "failed", children: "✗" }) : c.result.ok ? /* @__PURE__ */ jsx("span", { className: "state ok", "aria-label": "done", children: "✓" }) : null;
};
function OpCall({ c }) {
  var _a, _b, _c, _d, _e;
  const u = c.use;
  const op = u.op;
  const [v] = callVerb(c);
  const failed = ((_a = c.result) == null ? void 0 : _a.ok) === false;
  const key = "t:" + c.key;
  const files = ((_b = u.diff) == null ? void 0 : _b.files) ?? [];
  const added = files.reduce((n, f) => n + f.added, 0);
  const removed = files.reduce((n, f) => n + f.removed, 0);
  const done = ((_c = u.todos) == null ? void 0 : _c.filter((t) => t.status === "completed").length) ?? 0;
  const pathArg = (op === "read" || op === "edit" || op === "write") && (u.path || ((_d = files[0]) == null ? void 0 : _d.path));
  const quiet = (op === "edit" || op === "write") && !!u.diff && ((_e = c.result) == null ? void 0 : _e.ok) !== false;
  const arg = op === "run" ? u.summary || u.command || "" : u.summary ?? "";
  return /* @__PURE__ */ jsx(Details, { k: key, className: "tool op-" + op + (failed ? " failed" : "") + (op === "other" && /^(Waited|Read output|Stopped shell)$/.test(u.label ?? "") ? " quiet" : ""), defaultOpen: op === "todo", children: () => {
    var _a2, _b2, _c2, _d2, _e2, _f, _g, _h, _i, _j, _k, _l;
    return /* @__PURE__ */ jsxs(Fragment, { children: [
      /* @__PURE__ */ jsxs("summary", { title: fmt$1(u.time ?? ((_a2 = c.result) == null ? void 0 : _a2.time)), children: [
        /* @__PURE__ */ jsx("span", { className: "ico", children: opIcon(op) }),
        /* @__PURE__ */ jsx("span", { className: "t", children: v }),
        pathArg ? /* @__PURE__ */ jsx(PathText, { p: pathArg, link: op === "read" }) : arg ? /* @__PURE__ */ jsx("span", { className: "arg" + (op === "run" ? " cmdline" : ""), title: arg, children: arg }) : /* @__PURE__ */ jsx("span", { className: "arg" }),
        files.length > 0 && /* @__PURE__ */ jsxs("span", { className: "stat", children: [
          /* @__PURE__ */ jsxs("span", { className: "add", children: [
            "+",
            added
          ] }),
          " ",
          /* @__PURE__ */ jsxs("span", { className: "del", children: [
            "−",
            removed
          ] })
        ] }),
        op === "todo" && !!((_b2 = u.todos) == null ? void 0 : _b2.length) && /* @__PURE__ */ jsxs("span", { className: "stat plain", children: [
          done,
          "/",
          u.todos.length
        ] }),
        u.truncated && !u.diff && /* @__PURE__ */ jsx("span", { className: "stat plain", title: "the machine cut this input short", children: "truncated" }),
        stateOf(c)
      ] }),
      /* @__PURE__ */ jsxs("div", { className: "tb", children: [
        op === "run" && !!u.command && /* @__PURE__ */ jsxs("pre", { className: "cmd", children: [
          /* @__PURE__ */ jsx("span", { className: "prompt", children: "$" }),
          " ",
          u.command
        ] }),
        (op === "edit" || op === "write") && (u.diff ? /* @__PURE__ */ jsx(DiffView, { diff: u.diff, id: c.key }) : /* @__PURE__ */ jsxs(Fragment, { children: [
          !!pathArg && /* @__PURE__ */ jsx("div", { className: "pathline", children: /* @__PURE__ */ jsx(PathText, { p: pathArg }) }),
          !!((_c2 = u.args) == null ? void 0 : _c2.length) && /* @__PURE__ */ jsx(KV, { args: u.args }),
          u.input && /* @__PURE__ */ jsx(Capped, { id: c.key + ":in", max: 200, children: /* @__PURE__ */ jsx("pre", { className: "plain", children: u.input }) })
        ] })),
        op === "todo" && (((_d2 = u.todos) == null ? void 0 : _d2.length) ? /* @__PURE__ */ jsx(TodoList, { todos: u.todos }) : u.input ? /* @__PURE__ */ jsx(Capped, { id: c.key + ":in", max: 200, children: /* @__PURE__ */ jsx("pre", { className: "plain", children: u.input }) }) : null),
        (op === "read" || op === "search" || op === "fetch" || op === "agent" || op === "other") && !!((_e2 = u.args) == null ? void 0 : _e2.length) && /* @__PURE__ */ jsx(KV, { args: u.args }),
        op !== "todo" && !quiet && ((_f = c.result) == null ? void 0 : _f.html) && /* @__PURE__ */ jsx(Capped, { id: c.key + ":out", max: 240, children: /* @__PURE__ */ jsx("pre", { className: "out", dangerouslySetInnerHTML: { __html: c.result.html } }) }),
        op !== "todo" && !quiet && !((_g = c.result) == null ? void 0 : _g.html) && !!((_h = c.result) == null ? void 0 : _h.text) && /* @__PURE__ */ jsx(Capped, { id: c.key + ":out", max: op === "run" ? 240 : 200, children: /* @__PURE__ */ jsx("pre", { className: "plain result" + (failed ? " bad" : ""), children: c.result.text }) }),
        !u.diff && !((_i = u.args) == null ? void 0 : _i.length) && !u.command && !((_j = u.todos) == null ? void 0 : _j.length) && !((_k = c.result) == null ? void 0 : _k.text) && !((_l = c.result) == null ? void 0 : _l.html) && u.input && /* @__PURE__ */ jsx(Capped, { id: c.key + ":in", max: 200, children: /* @__PURE__ */ jsx("pre", { className: "plain", children: u.input }) })
      ] })
    ] });
  } });
}
const fmt = (t) => t ? new Date(t).toLocaleString() : void 0;
function Html({ html, cls }) {
  return /* @__PURE__ */ jsx("div", { className: cls, dangerouslySetInnerHTML: { __html: html ?? "" } });
}
function Call({ c }) {
  var _a, _b, _c, _d, _e, _f, _g, _h, _i;
  const fileHref = useContext(FileHrefCtx);
  if (c.kind === "thinking") {
    const first = (((_a = c.use) == null ? void 0 : _a.text) ?? "").split("\n").find((l) => l.trim()) ?? "";
    return /* @__PURE__ */ jsx(Details, { k: "t:" + c.key, className: "tool think", children: () => {
      var _a2;
      return /* @__PURE__ */ jsxs(Fragment, { children: [
        /* @__PURE__ */ jsxs("summary", { children: [
          /* @__PURE__ */ jsx("span", { className: "ico", children: "✦" }),
          /* @__PURE__ */ jsx("span", { className: "t", children: "Thought" }),
          /* @__PURE__ */ jsx("span", { className: "arg", children: first.replace(/^\*+|\*+$/g, "") })
        ] }),
        /* @__PURE__ */ jsx("pre", { className: "tool-body", children: (_a2 = c.use) == null ? void 0 : _a2.text })
      ] });
    } });
  }
  if ((_b = c.use) == null ? void 0 : _b.op) return /* @__PURE__ */ jsx(OpCall, { c });
  const name = ((_c = c.use) == null ? void 0 : _c.tool) ?? ((_d = c.result) == null ? void 0 : _d.tool) ?? "Tool";
  const orphan = !c.use && !((_e = c.result) == null ? void 0 : _e.tool);
  const arg = ((_f = c.use) == null ? void 0 : _f.summary) ?? (orphan ? ((_h = (((_g = c.result) == null ? void 0 : _g.text) ?? "").split("\n").find((l) => l.trim())) == null ? void 0 : _h.slice(0, 120)) ?? "" : "");
  const [v, noun] = orphan ? ["Result", ""] : verb(name);
  const isFile = noun === "file" && arg.startsWith("/") && !!fileHref;
  const failed = ((_i = c.result) == null ? void 0 : _i.ok) === false;
  return /* @__PURE__ */ jsx(Details, { k: "t:" + c.key, className: "tool" + (failed ? " failed" : "") + (orphan ? " quiet" : ""), children: () => {
    var _a2, _b2, _c2, _d2;
    return /* @__PURE__ */ jsxs(Fragment, { children: [
      /* @__PURE__ */ jsxs("summary", { title: fmt(((_a2 = c.use) == null ? void 0 : _a2.time) ?? ((_b2 = c.result) == null ? void 0 : _b2.time)), children: [
        /* @__PURE__ */ jsx("span", { className: "ico", children: toolIcon(name) }),
        /* @__PURE__ */ jsx("span", { className: "t", children: v }),
        arg && (isFile ? /* @__PURE__ */ jsx("a", { className: "arg fpath", href: fileHref(arg), children: arg }) : /* @__PURE__ */ jsx("span", { className: "arg", children: arg })),
        !c.result ? /* @__PURE__ */ jsx("span", { className: "state", children: "…" }) : failed ? /* @__PURE__ */ jsx("span", { className: "state bad", "aria-label": "failed", children: "✗" }) : c.result.ok ? /* @__PURE__ */ jsx("span", { className: "state ok", "aria-label": "done", children: "✓" }) : null
      ] }),
      ((_c2 = c.use) == null ? void 0 : _c2.input) && /* @__PURE__ */ jsx("pre", { className: "tool-body", children: c.use.input }),
      ((_d2 = c.result) == null ? void 0 : _d2.text) && /* @__PURE__ */ jsx("pre", { className: "tool-body result", children: c.result.text })
    ] });
  } });
}
function Body({ item }) {
  if (item.kind === "output") return /* @__PURE__ */ jsx("pre", { className: "out", dangerouslySetInnerHTML: { __html: item.html ?? "" } });
  return item.html != null ? /* @__PURE__ */ jsx(Html, { html: item.html, cls: "md" }) : /* @__PURE__ */ jsx("div", { className: "md", children: /* @__PURE__ */ jsx("p", { children: item.text }) });
}
function Ask({ row }) {
  const [use, result] = row.items;
  const questions = use.questions ?? [];
  const text = result ? result.text ?? stripTags(result.html) : "";
  const answers = result ? askAnswers(questions.map((q) => q.question), text) : null;
  const raw = result && !answers ? text.trim() : "";
  return /* @__PURE__ */ jsxs("div", { className: "ask", "data-id": row.key, title: fmt(use.time), children: [
    questions.map((q, i) => /* @__PURE__ */ jsxs("div", { className: "ask-item", children: [
      /* @__PURE__ */ jsx("div", { className: "ask-q", children: q.question }),
      (answers == null ? void 0 : answers[i]) ? /* @__PURE__ */ jsx("div", { className: "ask-a", children: answers[i] }) : !raw && /* @__PURE__ */ jsx("div", { className: "ask-none", children: result ? "Skipped" : "Waiting for your answer" })
    ] }, i)),
    raw && /* @__PURE__ */ jsx("pre", { className: "ask-raw", children: raw })
  ] });
}
function ChatRowImpl({ row }) {
  const first = row.items[0];
  switch (row.kind) {
    case "ask":
      return /* @__PURE__ */ jsx(Ask, { row });
    case "user":
      return /* @__PURE__ */ jsxs("div", { className: "msg user" + (first.pending ? " pending" : ""), "data-id": row.key, title: fmt(first.time), children: [
        /* @__PURE__ */ jsx("div", { className: "bubble" + (first.op === "slash" ? " slash" : ""), children: first.text ?? stripTags(first.html) }),
        first.pending && /* @__PURE__ */ jsx("span", { className: "sending", role: "status", children: first.pending === "late" ? "sent, not in the chat yet" : "sending…" })
      ] });
    case "text":
      return /* @__PURE__ */ jsx("div", { className: "msg asst", "data-id": row.key, title: fmt(first.time), children: /* @__PURE__ */ jsx(Body, { item: first }) });
    case "block": {
      const cmd = row.items.find((i) => i.kind === "command");
      const out = row.items.find((i) => i.kind === "output");
      const lines = (out == null ? void 0 : out.lines) ?? ((out == null ? void 0 : out.html) ? out.html.split("\n").length : 0);
      return /* @__PURE__ */ jsx(Details, { k: "b:" + row.key, className: "block", defaultOpen: lines <= 40, children: () => /* @__PURE__ */ jsxs(Fragment, { children: [
        /* @__PURE__ */ jsxs("summary", { children: [
          /* @__PURE__ */ jsx("span", { className: "prompt", children: "$" }),
          /* @__PURE__ */ jsx("span", { className: "cmd", children: (cmd == null ? void 0 : cmd.text) ?? "output" }),
          lines > 0 && /* @__PURE__ */ jsxs("span", { className: "state", children: [
            lines,
            " ",
            lines === 1 ? "line" : "lines"
          ] })
        ] }),
        out && /* @__PURE__ */ jsx(Body, { item: out })
      ] }) });
    }
    default: {
      const calls = pairCalls(row.items);
      if (calls.length === 1) return /* @__PURE__ */ jsx("div", { "data-id": row.key, children: /* @__PURE__ */ jsx(Call, { c: calls[0] }) });
      const tools = calls.filter((c) => c.kind === "tool");
      const label = tools.some((c) => {
        var _a;
        return (_a = c.use) == null ? void 0 : _a.op;
      }) ? groupPhrase(calls) : phrase(tools.map((c) => {
        var _a, _b;
        return ((_a = c.use) == null ? void 0 : _a.tool) ?? ((_b = c.result) == null ? void 0 : _b.tool) ?? "Tool";
      }), calls.length - tools.length);
      const dt = diffTotals(calls);
      const bad = tools.some((c) => {
        var _a;
        return ((_a = c.result) == null ? void 0 : _a.ok) === false;
      });
      const pending = tools.some((c) => !c.result);
      const ok = tools.length > 0 && tools.every((c) => {
        var _a;
        return ((_a = c.result) == null ? void 0 : _a.ok) === true;
      });
      return /* @__PURE__ */ jsx(Details, { k: "g:" + row.key, className: "tools", children: () => /* @__PURE__ */ jsxs(Fragment, { children: [
        /* @__PURE__ */ jsxs("summary", { children: [
          /* @__PURE__ */ jsx("span", { className: "ico", children: "⋯" }),
          /* @__PURE__ */ jsx("span", { className: "t", children: label }),
          (dt.added > 0 || dt.removed > 0) && /* @__PURE__ */ jsxs("span", { className: "stat", children: [
            /* @__PURE__ */ jsxs("span", { className: "add", children: [
              "+",
              dt.added
            ] }),
            " ",
            /* @__PURE__ */ jsxs("span", { className: "del", children: [
              "−",
              dt.removed
            ] })
          ] }),
          bad ? /* @__PURE__ */ jsx("span", { className: "state bad", "aria-label": "failed", children: "✗" }) : pending ? /* @__PURE__ */ jsx("span", { className: "state", children: "…" }) : ok ? /* @__PURE__ */ jsx("span", { className: "state ok", "aria-label": "done", children: "✓" }) : null
        ] }),
        /* @__PURE__ */ jsx("div", { className: "tool-list", children: calls.map((c) => /* @__PURE__ */ jsx(Call, { c }, c.key)) })
      ] }) });
    }
  }
}
function stripTags(html) {
  return (html ?? "").replace(/<[^>]*>/g, "").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
}
const ChatRow = memo(ChatRowImpl, (a, b) => a.row.stamp === b.row.stamp && a.row.kind === b.row.kind);
function choiceKeys(b, key) {
  var _a;
  const keys = (b.choices ?? []).map((c) => c.key);
  const to = keys.indexOf(key);
  const from = b.selected ? keys.indexOf(b.selected) : -1;
  if (to < 0) return [];
  const exact = (_a = b.choices) == null ? void 0 : _a[to].keys;
  if (exact == null ? void 0 : exact.length) return exact;
  if (b.direct && Number(key) <= 9) return [key];
  if (from < 0) return [key];
  const d = to - from;
  return [...Array(Math.abs(d)).fill(d > 0 ? "down" : "up"), b.multi ? "space" : "enter"];
}
function submitKeys(b) {
  var _a;
  if (b.nextKey) return [b.nextKey];
  return ((_a = b.choices) == null ? void 0 : _a.some((c) => c.writeIn && c.key === b.selected)) ? ["up", "enter"] : ["enter"];
}
const UNLOCK_MS = 1500;
const TYPE_DELAY_MS = 250;
function ChoiceBar({ blocked, onKeys, onText }) {
  const sig = JSON.stringify(blocked);
  const [sending, setSending] = useState(false);
  const [locked, setLocked] = useState(null);
  const [ticks, setTicks] = useState({});
  const [text, setText] = useState("");
  const inFlight = useRef(false);
  const timer = useRef();
  useEffect(() => {
    setLocked(null);
    setTicks({});
  }, [sig]);
  useEffect(() => {
    setText("");
  }, [blocked.step, blocked.question]);
  useEffect(() => () => clearTimeout(timer.current), []);
  const choices = blocked.choices ?? [];
  if (!choices.length) return null;
  const disabled = sending || locked === sig;
  const { multi, writing } = blocked;
  const nav = blocked.nav ?? [];
  const [at, of] = (blocked.step ?? "").split("/");
  const run = async (action) => {
    if (inFlight.current || locked === sig) return;
    inFlight.current = true;
    setSending(true);
    clearTimeout(timer.current);
    try {
      await action();
      setLocked(sig);
      timer.current = setTimeout(() => {
        setLocked(null);
        setTicks({});
      }, UNLOCK_MS);
    } catch {
      setTicks({});
    } finally {
      inFlight.current = false;
      setSending(false);
    }
  };
  const press = (keys) => {
    if (keys.length) void run(async () => onKeys(keys));
  };
  const checked = (c) => ticks[c.key] ?? !!c.checked;
  const pick = (c) => {
    if (inFlight.current || locked === sig) return;
    if (multi && !c.writeIn) setTicks((t) => ({ ...t, [c.key]: !checked(c) }));
    press(choiceKeys(blocked, c.key));
  };
  const write = (c) => {
    const value = text.trim();
    if (!value || !onText) return;
    void run(async () => {
      if (!writing) {
        await onKeys(choiceKeys(blocked, c.key));
        await new Promise((r) => setTimeout(r, TYPE_DELAY_MS));
      }
      if (blocked.direct) await onKeys(["ctrl+u"]);
      await onText(value);
      await onKeys(["enter"]);
      setText("");
    });
  };
  const short = !blocked.step && !multi && !nav.includes("back") && choices.length <= 3 && choices.every((c) => c.label.length <= 24 && !c.writeIn);
  const badge = (c) => c.recommended && /* @__PURE__ */ jsx("span", { className: "badge", children: "Recommended" });
  const option = (c) => {
    if (c.writeIn && onText) {
      const given = c.checked ? c.label : "";
      return /* @__PURE__ */ jsxs("form", { className: "writein", onSubmit: (e) => {
        e.preventDefault();
        write(c);
      }, children: [
        /* @__PURE__ */ jsx("span", { className: "opt-n", children: c.key }),
        /* @__PURE__ */ jsx(
          "input",
          {
            type: "text",
            "aria-label": "Write your answer",
            placeholder: given ? `Your answer: ${given}` : "Write your own answer",
            value: text,
            onChange: (e) => setText(e.target.value)
          }
        ),
        /* @__PURE__ */ jsx("button", { type: "submit", disabled: disabled || !text.trim(), children: "Send" })
      ] }, c.key);
    }
    const on = checked(c);
    return /* @__PURE__ */ jsxs(
      "button",
      {
        type: "button",
        role: multi ? "checkbox" : "radio",
        "aria-checked": on,
        disabled: disabled || writing,
        className: "opt" + (c.key === blocked.selected ? " chosen" : ""),
        onClick: () => pick(c),
        children: [
          /* @__PURE__ */ jsx("span", { className: "opt-n", children: c.key }),
          /* @__PURE__ */ jsx("span", { className: "mark", "aria-hidden": "true" }),
          /* @__PURE__ */ jsxs("span", { className: "opt-label", children: [
            c.label,
            badge(c)
          ] })
        ]
      },
      c.key
    );
  };
  const skip = /* @__PURE__ */ jsx("button", { type: "button", className: "ghost", disabled, onClick: () => press(["esc"]), children: blocked.direct ? "Skip" : "Esc" });
  return /* @__PURE__ */ jsxs("div", { className: "blocked chat-col", role: "group", "aria-label": "Agent is waiting for your answer", children: [
    /* @__PURE__ */ jsxs("div", { className: "blocked-head", children: [
      /* @__PURE__ */ jsx("span", { className: "blocked-label", children: "Waiting for you" }),
      of && /* @__PURE__ */ jsxs("span", { className: "blocked-step", children: [
        "Question ",
        at,
        " of ",
        of
      ] })
    ] }),
    blocked.question && /* @__PURE__ */ jsx("div", { className: "blocked-q", children: blocked.question }),
    short ? /* @__PURE__ */ jsxs("div", { className: "quick", children: [
      choices.map((c) => /* @__PURE__ */ jsxs(
        "button",
        {
          type: "button",
          disabled,
          className: c.key === blocked.selected ? "chosen" : void 0,
          onClick: () => pick(c),
          children: [
            c.key,
            ". ",
            c.label,
            badge(c)
          ]
        },
        c.key
      )),
      skip
    ] }) : /* @__PURE__ */ jsxs(Fragment, { children: [
      /* @__PURE__ */ jsx("div", { className: "opts", role: multi ? "group" : "radiogroup", "aria-label": "Options", children: choices.map(option) }),
      /* @__PURE__ */ jsxs("div", { className: "quick", children: [
        nav.includes("back") && /* @__PURE__ */ jsx("button", { type: "button", className: "ghost", disabled, onClick: () => press([writing ? "esc" : "left"]), children: "Back" }),
        multi && !writing && /* @__PURE__ */ jsx("button", { type: "button", className: "primary", disabled, onClick: () => press(submitKeys(blocked)), children: nav.includes("next") ? "Next" : "Submit" }),
        !multi && !writing && nav.includes("next") && /* @__PURE__ */ jsx("button", { type: "button", className: "ghost", disabled, onClick: () => press(["right"]), children: "Next" }),
        !writing && (!blocked.direct || nav.includes("skip")) && skip
      ] })
    ] })
  ] });
}
const IDLE_MS = 150;
const SETTLE_CAP_MS = 300;
const NATIVE_ANCHOR = typeof CSS !== "undefined" && typeof CSS.supports === "function" && CSS.supports("overflow-anchor", "auto");
function VirtualListInner({ items, getKey, render, estimate = 90, overscan = 900, className = "", onPinnedChange, header }, ref) {
  const sc = useRef(null);
  const heights = useRef(/* @__PURE__ */ new Map());
  const nodes = useRef(/* @__PURE__ */ new Map());
  const [ready, setReady] = useState(false);
  const [version, setVersion] = useState(0);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewport, setViewport] = useState(() => typeof window === "undefined" ? 800 : window.innerHeight);
  const pinned = useRef(true);
  const ro = useRef(null);
  const touching = useRef(false);
  const lastActivity = useRef(0);
  const lastTop = useRef(0);
  const touchY = useRef(0);
  const idleTimer = useRef(void 0);
  const hasItems = items.length > 0;
  const offs = useMemo(
    () => offsets(items.length, heights.current, (i) => getKey(items[i]), estimate),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [items, version, estimate]
  );
  const total = offs[items.length];
  const effTop = pinned.current ? Math.max(0, total - viewport) : scrollTop;
  const ov = ready ? overscan : Math.min(overscan, 200);
  const w = computeWindow(offs, effTop, viewport, ov);
  const live = useRef({ offs, viewport, ov, w });
  live.current = { offs, viewport, ov, w };
  const scrollRaf = useRef(0);
  const measure = useCallback(() => {
    let changed = false;
    let above = 0;
    const el = sc.current;
    const top = (el == null ? void 0 : el.scrollTop) ?? 0;
    const o = offs;
    items.forEach((it, i) => {
      const n = nodes.current.get(getKey(it));
      if (!n) return;
      const h = n.offsetHeight;
      if (h <= 0) return;
      const k = getKey(it);
      const prev = heights.current.get(k) ?? estimate;
      if (Math.abs(prev - h) > 0.5) {
        heights.current.set(k, h);
        changed = true;
        if (o[i + 1] <= top) above += h - prev;
      } else if (!heights.current.has(k)) heights.current.set(k, h);
    });
    if (changed) {
      if (above && el && !pinned.current && !NATIVE_ANCHOR) el.scrollTop = top + above;
      setVersion((v) => v + 1);
    }
  }, [items, getKey, estimate, offs]);
  const interacting = () => touching.current || Date.now() - lastActivity.current < IDLE_MS;
  const stick = (force = false) => {
    const el = sc.current;
    if (!el || !force && interacting()) return;
    const target = el.scrollHeight - (el.clientHeight || 0);
    if (Math.abs(el.scrollTop - target) > 1) el.scrollTop = el.scrollHeight;
    lastTop.current = el.scrollTop;
  };
  useLayoutEffect(() => {
    const el = sc.current;
    if (!el) return;
    const size = () => setViewport(el.clientHeight || window.innerHeight);
    size();
    if (typeof ResizeObserver === "undefined") return;
    const obs = new ResizeObserver(() => {
      size();
    });
    obs.observe(el);
    ro.current = new ResizeObserver(() => measure());
    nodes.current.forEach((n) => {
      var _a;
      return (_a = ro.current) == null ? void 0 : _a.observe(n);
    });
    return () => {
      var _a;
      obs.disconnect();
      (_a = ro.current) == null ? void 0 : _a.disconnect();
    };
  }, []);
  useLayoutEffect(() => {
    measure();
    if (pinned.current) stick();
  });
  useEffect(() => {
    if (ready) return;
    const cap = setTimeout(() => setReady(true), SETTLE_CAP_MS);
    return () => clearTimeout(cap);
  }, [ready, hasItems]);
  useEffect(() => {
    if (ready || !hasItems) return;
    const f1 = requestAnimationFrame(() => setReady(true));
    return () => cancelAnimationFrame(f1);
  }, [ready, hasItems, version]);
  const bump = () => {
    lastActivity.current = Date.now();
    clearTimeout(idleTimer.current);
    idleTimer.current = setTimeout(() => {
      if (pinned.current) stick();
    }, IDLE_MS + 20);
  };
  useEffect(() => () => {
    clearTimeout(idleTimer.current);
    cancelAnimationFrame(scrollRaf.current);
  }, []);
  const unpin = () => {
    if (!pinned.current) return;
    pinned.current = false;
    if (sc.current) setScrollTop(sc.current.scrollTop);
    onPinnedChange == null ? void 0 : onPinnedChange(false);
  };
  const onTouchStart = (e) => {
    var _a;
    touching.current = true;
    touchY.current = ((_a = e.touches[0]) == null ? void 0 : _a.clientY) ?? 0;
    bump();
  };
  const onTouchMove = (e) => {
    var _a;
    const y = ((_a = e.touches[0]) == null ? void 0 : _a.clientY) ?? 0;
    if (y - touchY.current > 2) unpin();
    touchY.current = y;
    bump();
  };
  const onTouchEnd = () => {
    touching.current = false;
    bump();
  };
  const onWheel = (e) => {
    if (e.deltaY < 0) unpin();
    bump();
  };
  const onScroll = () => {
    const el = sc.current;
    if (!el) return;
    const delta = el.scrollTop - lastTop.current;
    lastTop.current = el.scrollTop;
    const user = interacting();
    if (user) bump();
    if (user && delta < -1) unpin();
    const p = !(user && delta < -1) && atBottom(el.scrollTop, el.clientHeight || viewport, el.scrollHeight);
    if (p !== pinned.current) {
      pinned.current = p;
      if (!p) setScrollTop(el.scrollTop);
      onPinnedChange == null ? void 0 : onPinnedChange(p);
    }
    if (!pinned.current && !scrollRaf.current) {
      scrollRaf.current = requestAnimationFrame(() => {
        scrollRaf.current = 0;
        const e = sc.current;
        if (!e || pinned.current) return;
        const c = live.current;
        const n = computeWindow(c.offs, e.scrollTop, c.viewport, c.ov);
        if (n.start !== c.w.start || n.end !== c.w.end) setScrollTop(e.scrollTop);
      });
    }
  };
  useImperativeHandle(ref, () => ({
    scrollToBottom() {
      pinned.current = true;
      onPinnedChange == null ? void 0 : onPinnedChange(true);
      touching.current = false;
      lastActivity.current = 0;
      stick(true);
      setVersion((v) => v + 1);
    },
    scrollToIndex(i) {
      pinned.current = false;
      onPinnedChange == null ? void 0 : onPinnedChange(false);
      const y = Math.max(0, (offs[i] ?? 0) - 60);
      if (sc.current) {
        sc.current.scrollTop = y;
        lastTop.current = y;
      }
      setScrollTop(y);
    }
  }));
  return /* @__PURE__ */ jsx("div", { className: "chat-scroll " + className, ref: sc, onScroll, onTouchStart, onTouchMove, onTouchEnd, onTouchCancel: onTouchEnd, onWheel, "data-testid": "chat-scroll", "data-ready": ready ? "true" : "false", children: /* @__PURE__ */ jsxs("div", { className: "chat-col", style: ready ? void 0 : { opacity: 0 }, children: [
    header,
    /* @__PURE__ */ jsx("div", { className: "chat-pad", style: { height: w.padTop }, "aria-hidden": "true" }),
    items.slice(w.start, w.end).map((it, n) => {
      const k = getKey(it);
      return /* @__PURE__ */ jsx(
        "div",
        {
          className: "vrow",
          "data-key": k,
          ref: (el) => {
            var _a, _b;
            const prev = nodes.current.get(k);
            if (prev && prev !== el) (_a = ro.current) == null ? void 0 : _a.unobserve(prev);
            if (el) {
              nodes.current.set(k, el);
              (_b = ro.current) == null ? void 0 : _b.observe(el);
            } else nodes.current.delete(k);
          },
          children: render(it, w.start + n)
        },
        k
      );
    }),
    /* @__PURE__ */ jsx("div", { className: "chat-pad", style: { height: w.padBottom }, "aria-hidden": "true" })
  ] }) });
}
const VirtualList = forwardRef(VirtualListInner);
const keyOf = (r) => r.key;
const ChatView = forwardRef(function ChatView2({ items, loading, error, blocked, status, offline, onKeys, onText, fileHref, cwd, onNavigate, searchOpen, onSearchClose, footer, className = "" }, ref) {
  const list = useRef(null);
  const menuAsks = !!(blocked == null ? void 0 : blocked.step) && !offline && !!onKeys;
  const rows = useMemo(() => buildRows(items).filter((r) => !(menuAsks && r.kind === "ask" && r.items.length === 1)), [items, menuAsks]);
  const [pinned, setPinned] = useState(true);
  const [needle, setNeedle] = useState("");
  const [hit, setHit] = useState(0);
  const open = useRef(/* @__PURE__ */ new Set());
  const openCtx = useMemo(() => ({ has: (k) => open.current.has(k), set: (k, v) => {
    if (v) open.current.add(k);
    else open.current.delete(k);
  } }), []);
  useImperativeHandle(ref, () => ({ scrollToBottom: () => {
    var _a;
    return (_a = list.current) == null ? void 0 : _a.scrollToBottom();
  } }));
  const matches2 = useMemo(() => {
    const n = needle.trim().toLowerCase();
    if (!n) return [];
    return rows.flatMap((r, i) => r.items.some((it) => (it.text ?? stripTags(it.html) + " " + (it.summary ?? "")).toLowerCase().includes(n)) ? [i] : []);
  }, [rows, needle]);
  const jump = (d) => {
    var _a;
    if (!matches2.length) return;
    const n = (hit + d + matches2.length) % matches2.length;
    setHit(n);
    (_a = list.current) == null ? void 0 : _a.scrollToIndex(matches2[n]);
  };
  const onClick = (e) => {
    var _a, _b, _c;
    const t = e.target;
    const copy = t.closest(".codeblk .copy");
    if (copy) {
      const code = ((_b = (_a = copy.closest(".codeblk")) == null ? void 0 : _a.querySelector("code")) == null ? void 0 : _b.textContent) ?? "";
      void ((_c = navigator.clipboard) == null ? void 0 : _c.writeText(code).then(() => {
        copy.textContent = "Copied";
        setTimeout(() => {
          copy.textContent = "Copy";
        }, 1500);
      }));
      return;
    }
    const a = t.closest("a[href]");
    if (a && a.target !== "_blank" && /^https?:/i.test(a.getAttribute("href") ?? "") && a.origin !== window.location.origin && !e.metaKey && !e.ctrlKey && !e.shiftKey && e.button === 0) {
      e.preventDefault();
      window.open(a.href, "_blank", "noopener,noreferrer");
      return;
    }
    if (!a || !onNavigate || a.target === "_blank" || e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
    if (onNavigate(a.href, a)) e.preventDefault();
  };
  const header = loading ? /* @__PURE__ */ jsxs("div", { className: "skel-chat", "aria-hidden": "true", children: [
    /* @__PURE__ */ jsx("div", { className: "skel bubble-r" }),
    /* @__PURE__ */ jsx("div", { className: "skel line w90" }),
    /* @__PURE__ */ jsx("div", { className: "skel line w80" }),
    /* @__PURE__ */ jsx("div", { className: "skel tool" })
  ] }) : rows.length === 0 ? /* @__PURE__ */ jsx("p", { className: "empty chat-empty", children: error ?? "Nothing here yet." }) : null;
  return /* @__PURE__ */ jsxs("div", { className: "chat " + className, onClick, children: [
    searchOpen && /* @__PURE__ */ jsxs("div", { className: "chat-search", role: "search", children: [
      /* @__PURE__ */ jsx(
        "input",
        {
          type: "search",
          autoFocus: true,
          "aria-label": "Search in chat",
          placeholder: "Search in chat",
          value: needle,
          onChange: (e) => {
            setNeedle(e.target.value);
            setHit(0);
          },
          onKeyDown: (e) => {
            if (e.key === "Enter") jump(e.shiftKey ? -1 : 1);
            if (e.key === "Escape") onSearchClose == null ? void 0 : onSearchClose();
          }
        }
      ),
      /* @__PURE__ */ jsx("span", { className: "muted", "aria-live": "polite", children: needle ? `${matches2.length ? hit + 1 : 0}/${matches2.length}` : "" }),
      /* @__PURE__ */ jsx("button", { type: "button", className: "icon", "aria-label": "Previous match", onClick: () => jump(-1), children: "↑" }),
      /* @__PURE__ */ jsx("button", { type: "button", className: "icon", "aria-label": "Next match", onClick: () => jump(1), children: "↓" })
    ] }),
    /* @__PURE__ */ jsx(FileHrefCtx.Provider, { value: fileHref ?? null, children: /* @__PURE__ */ jsx(CwdCtx.Provider, { value: cwd, children: /* @__PURE__ */ jsx(OpenCtx.Provider, { value: openCtx, children: /* @__PURE__ */ jsx(VirtualList, { ref: list, items: rows, getKey: keyOf, onPinnedChange: setPinned, header, render: (r) => /* @__PURE__ */ jsx(ChatRow, { row: r }) }) }) }) }),
    footer,
    blocked && !offline && onKeys && /* @__PURE__ */ jsx(ChoiceBar, { blocked, onText, onKeys: async (keys) => {
      var _a;
      await onKeys(keys);
      (_a = list.current) == null ? void 0 : _a.scrollToBottom();
    } }),
    !pinned && /* @__PURE__ */ jsx("button", { type: "button", className: "jump show", onClick: () => {
      var _a;
      return (_a = list.current) == null ? void 0 : _a.scrollToBottom();
    }, children: "Jump to latest" }),
    status === "working" && !offline && /* @__PURE__ */ jsxs("div", { className: "live live-working", role: "status", children: [
      /* @__PURE__ */ jsx("span", { className: "dot", "aria-hidden": "true" }),
      "working…"
    ] })
  ] });
});
const s = { width: 20, height: 20, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: 1.8, strokeLinecap: "round", strokeLinejoin: "round", "aria-hidden": true };
const IconSidebar = () => /* @__PURE__ */ jsxs("svg", { ...s, children: [
  /* @__PURE__ */ jsx("rect", { x: "3", y: "4", width: "18", height: "16", rx: "3" }),
  /* @__PURE__ */ jsx("path", { d: "M9 4v16" })
] });
const IconBack = () => /* @__PURE__ */ jsx("svg", { ...s, children: /* @__PURE__ */ jsx("path", { d: "m15 18-6-6 6-6" }) });
const IconMore = () => /* @__PURE__ */ jsxs("svg", { ...s, children: [
  /* @__PURE__ */ jsx("circle", { cx: "5", cy: "12", r: "1" }),
  /* @__PURE__ */ jsx("circle", { cx: "12", cy: "12", r: "1" }),
  /* @__PURE__ */ jsx("circle", { cx: "19", cy: "12", r: "1" })
] });
const IconTerminal = () => /* @__PURE__ */ jsxs("svg", { ...s, children: [
  /* @__PURE__ */ jsx("path", { d: "m4 17 6-5-6-5" }),
  /* @__PURE__ */ jsx("path", { d: "M12 19h8" })
] });
const IconChat = () => /* @__PURE__ */ jsx("svg", { ...s, children: /* @__PURE__ */ jsx("path", { d: "M21 12a8 8 0 0 1-11.6 7.1L4 20l1-4.6A8 8 0 1 1 21 12Z" }) });
const IconPlus = () => /* @__PURE__ */ jsx("svg", { ...s, children: /* @__PURE__ */ jsx("path", { d: "M12 5v14M5 12h14" }) });
const IconUp = () => /* @__PURE__ */ jsx("svg", { ...s, children: /* @__PURE__ */ jsx("path", { d: "M12 19V5M5 12l7-7 7 7" }) });
const IconFile = () => /* @__PURE__ */ jsxs("svg", { ...s, children: [
  /* @__PURE__ */ jsx("path", { d: "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8Z" }),
  /* @__PURE__ */ jsx("path", { d: "M14 3v5h5" })
] });
function slashMatches(text, commands) {
  if (!/^\/[^\s]*$/.test(text)) return [];
  const t = text.toLowerCase();
  return commands.filter((c) => c.name.toLowerCase().startsWith(t) && c.name.toLowerCase() !== t).slice(0, 60);
}
const none = [];
const BLOCKED_EXTS = ["exe", "msi", "bat", "cmd", "com", "scr", "ps1", "sh", "bash", "zsh", "command", "app", "dmg", "pkg", "apk", "jar", "vbs"];
const ATTACH_ACCEPT = "";
function isAttachable(f) {
  const ext = f.name.includes(".") ? f.name.slice(f.name.lastIndexOf(".") + 1).toLowerCase() : "";
  if (BLOCKED_EXTS.includes(ext)) return false;
  return !["application/x-msdownload", "application/x-sh", "application/x-msi"].includes(f.type);
}
function Composer({ draftKey, storage = defaultStorage, commands = none, terminal = false, attachments = none, uploading = false, onRemoveAttachment, onFiles, onSend, onKey }) {
  const [text, setText] = useState(() => storage.get("draft:" + draftKey) ?? "");
  const [sel, setSel] = useState(0);
  const [dismissed, setDismissed] = useState(false);
  const ta = useRef(null);
  const file = useRef(null);
  const id = useId();
  const popId = "slash-" + id;
  useEffect(() => {
    storage.set("draft:" + draftKey, text || null);
  }, [text, draftKey, storage]);
  useEffect(() => {
    const t = ta.current;
    if (t) {
      t.style.height = "auto";
      t.style.height = Math.min(t.scrollHeight, 220) + "px";
    }
  }, [text]);
  const options = useMemo(() => dismissed ? [] : slashMatches(text, commands), [text, commands, dismissed]);
  const open = options.length > 0;
  const pick = (c) => {
    var _a;
    setText(c.name + " ");
    setSel(0);
    (_a = ta.current) == null ? void 0 : _a.focus();
  };
  const coarse = typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
  const send = async () => {
    const t = text.trimEnd();
    if (!t && attachments.length === 0) return;
    setText("");
    setDismissed(false);
    await onSend(t);
  };
  const keydown = (e) => {
    if (open) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setSel((s2) => (s2 + 1) % options.length);
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setSel((s2) => (s2 - 1 + options.length) % options.length);
        return;
      }
      if (e.key === "Tab" || e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        pick(options[Math.min(sel, options.length - 1)]);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        setDismissed(true);
        return;
      }
    }
    if (e.key === "Enter" && !e.shiftKey && !coarse && !e.nativeEvent.isComposing) {
      e.preventDefault();
      void send();
    }
  };
  const paste = (e) => {
    const files = [...e.clipboardData.files].filter(isAttachable);
    if (files.length && onFiles) {
      e.preventDefault();
      onFiles(files);
    }
  };
  return /* @__PURE__ */ jsxs("div", { className: "composer-wrap", children: [
    /* @__PURE__ */ jsx("div", { className: "slash-pop", role: "listbox", id: popId, "aria-label": "Commands", hidden: !open, children: options.map((c, i) => /* @__PURE__ */ jsxs("div", { id: `${popId}-${i}`, role: "option", "aria-selected": i === sel, onMouseDown: (e) => {
      e.preventDefault();
      pick(c);
    }, children: [
      /* @__PURE__ */ jsx("span", { className: "slash-name", children: c.name }),
      /* @__PURE__ */ jsx("span", { className: "slash-desc", children: c.description })
    ] }, c.name)) }),
    /* @__PURE__ */ jsxs("div", { className: "composer", children: [
      attachments.length > 0 && /* @__PURE__ */ jsx("div", { className: "attachments", children: attachments.map((a) => /* @__PURE__ */ jsxs("span", { className: "attachment", title: a.path, children: [
        a.preview && /* @__PURE__ */ jsx("img", { className: "thumb", src: a.preview, alt: "" }),
        a.name,
        /* @__PURE__ */ jsx("button", { type: "button", "aria-label": "Remove " + a.name, onClick: () => onRemoveAttachment == null ? void 0 : onRemoveAttachment(a), children: "×" })
      ] }, a.path)) }),
      /* @__PURE__ */ jsx(
        "textarea",
        {
          ref: ta,
          rows: 1,
          value: text,
          "aria-label": "Message",
          "aria-autocomplete": "list",
          "aria-controls": popId,
          "aria-expanded": open,
          "aria-activedescendant": open ? `${popId}-${Math.min(sel, options.length - 1)}` : void 0,
          placeholder: uploading ? "Uploading…" : attachments.length ? "Add a message, or send the file" : terminal ? "Type into the terminal" : "Type a message",
          onChange: (e) => {
            setText(e.target.value);
            setSel(0);
            setDismissed(false);
          },
          onKeyDown: keydown,
          onPaste: paste
        }
      ),
      /* @__PURE__ */ jsxs("div", { className: "composer-row", children: [
        onFiles && /* @__PURE__ */ jsxs(Fragment, { children: [
          /* @__PURE__ */ jsx(
            "input",
            {
              ref: file,
              className: "hidden-file",
              type: "file",
              accept: void 0,
              multiple: true,
              tabIndex: -1,
              "aria-label": "Attach a file",
              onChange: (e) => {
                var _a;
                if ((_a = e.target.files) == null ? void 0 : _a.length) {
                  const ok = [...e.target.files].filter(isAttachable);
                  if (ok.length) onFiles == null ? void 0 : onFiles(ok);
                }
                e.target.value = "";
              }
            }
          ),
          /* @__PURE__ */ jsx("button", { type: "button", className: "icon attach", title: "Attach a file (paste and drop work too)", "aria-label": "Attach a file", onClick: () => {
            var _a;
            return (_a = file.current) == null ? void 0 : _a.click();
          }, children: /* @__PURE__ */ jsx(IconPlus, {}) })
        ] }),
        terminal && /* @__PURE__ */ jsxs(Fragment, { children: [
          /* @__PURE__ */ jsx("button", { type: "button", className: "key", title: "Esc", onClick: () => onKey == null ? void 0 : onKey("esc"), children: "esc" }),
          /* @__PURE__ */ jsx("button", { type: "button", className: "key", title: "Ctrl-C", onClick: () => onKey == null ? void 0 : onKey("ctrl+c"), children: "^C" })
        ] }),
        /* @__PURE__ */ jsx("span", { className: "grow" }),
        /* @__PURE__ */ jsx("button", { type: "button", className: "send", "aria-label": "Send", onClick: () => void send(), children: /* @__PURE__ */ jsx(IconUp, {}) })
      ] })
    ] })
  ] });
}
function PaneHeader({ title, agent = "", session, status = "", statusText = "", cwd, leading, view = "chat", onToggleView, actions }) {
  return /* @__PURE__ */ jsxs("header", { className: "pane-bar", children: [
    leading,
    /* @__PURE__ */ jsxs("div", { className: "who", title: cwd || void 0, children: [
      /* @__PURE__ */ jsx("span", { className: "badge-a", "data-agent": agentKey(agent), "aria-hidden": "true", children: agentIcon(agent) }),
      /* @__PURE__ */ jsx("h1", { className: "name", children: title }),
      session && /* @__PURE__ */ jsx("span", { className: "pill", children: session }),
      /* @__PURE__ */ jsx("span", { className: "state state-" + (status || "none"), role: "status", children: statusText })
    ] }),
    onToggleView && /* @__PURE__ */ jsx("button", { type: "button", className: "icon tgl" + (view === "terminal" ? " on" : ""), "aria-pressed": view === "terminal", "aria-label": "Terminal", title: view === "terminal" ? "Back to chat" : "Terminal", onClick: onToggleView, children: view === "terminal" ? /* @__PURE__ */ jsx(IconChat, {}) : /* @__PURE__ */ jsx(IconTerminal, {}) }),
    actions
  ] });
}
const sessionDrafts = webStorage(() => sessionStorage, "klark:");
function readerClass(agent) {
  if (!agent) return "shell";
  const k = agentKey(agent);
  return k === "claude" ? "claude" : k === "opencode" ? "opencode" : k === "codex" ? "codex" : k === "agy" ? "agy" : k === "karya" ? "karya" : k === "other" ? "generic" : "devin";
}
function sizeLabel(n) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(n < 10 * 1024 ? 1 : 0)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}
const LATE_MS = 3e4;
const GIVE_UP_MS = 10 * 6e4;
let pendingSeq = 0;
const squash = (s2) => s2.replace(/\s+/g, " ").trim();
function unseen(pending, items) {
  if (!pending.length) return pending;
  const used = /* @__PURE__ */ new Set();
  return pending.filter((p) => {
    const hit = items.find((i) => !p.seen.has(i.id) && !used.has(i.id) && squash(i.text ?? stripTags(i.html)).includes(p.want.slice(0, 200)));
    if (hit) used.add(hit.id);
    return !hit;
  });
}
function HubPane({
  transport,
  machine,
  pane,
  info,
  online,
  session = "",
  view,
  onViewChange,
  canType = true,
  readOnlyText = "Read-only",
  offlineText = "Machine offline",
  leading,
  renderActions,
  commands = [],
  onNavigate,
  offerHref = (o) => o.url,
  drafts = sessionDrafts,
  imageLine = (p) => `[image from hub] ${p}`
}) {
  var _a, _b;
  const term = useRef(null);
  const list = useRef(null);
  const chat = useChat(transport, machine, pane, view === "terminal", term);
  const offline = !online;
  const [searchOpen, setSearchOpen] = useState(false);
  const [attachments, setAttachments] = useState([]);
  const [uploading, setUploading] = useState(false);
  const [toast, setToast] = useState(null);
  const [dropping, setDropping] = useState(false);
  const [pending, setPending] = useState([]);
  useEffect(() => {
    setAttachments([]);
    setToast(null);
  }, [machine, pane]);
  const paneKey = machine + "\n" + pane;
  const mine = useMemo(() => unseen(pending.filter((p) => p.pane === paneKey), chat.items), [pending, paneKey, chat.items]);
  const items = useMemo(() => mine.length ? [...chat.items, ...mine.map((p) => p.item)] : chat.items, [chat.items, mine]);
  useEffect(() => {
    setPending((cur) => {
      const left = unseen(cur.filter((p) => p.pane === paneKey), chat.items);
      const next = cur.filter((p) => p.pane !== paneKey || left.includes(p));
      return next.length === cur.length ? cur : next;
    });
  }, [chat.items, paneKey]);
  useEffect(() => {
    if (!pending.length) return;
    const due = Math.min(...pending.map((p) => p.at + (p.item.pending === "late" ? GIVE_UP_MS : LATE_MS)));
    const t = setTimeout(() => setPending((cur) => cur.filter((p) => Date.now() - p.at < GIVE_UP_MS).map((p) => p.item.pending !== "late" && Date.now() - p.at >= LATE_MS ? { ...p, item: { ...p.item, id: p.item.id + "-late", pending: "late" } } : p)), Math.max(0, due - Date.now()) + 50);
    return () => clearTimeout(t);
  }, [pending]);
  const agent = info ? paneAgent(info) : "";
  const status = offline ? "" : ((_b = (_a = chat.blocked) == null ? void 0 : _a.choices) == null ? void 0 : _b.length) ? "blocked" : info ? paneStatus(info) : "";
  const title = info ? displayName(info) : pane;
  const statusText = offline ? "offline" : chat.live === "retrying" ? "reconnecting…" : status === "working" ? "working…" : status === "blocked" ? "needs you" : status === "idle" ? "idle" : "";
  const notSent = (e) => setToast({ text: `Not sent: ${e.message}`, bad: true });
  const keys = (k) => transport.keys(machine, pane, k).catch(notSent);
  const dropPreview = (a) => {
    if (a.preview) try {
      URL.revokeObjectURL(a.preview);
    } catch {
    }
  };
  const send = async (text) => {
    var _a2;
    const lines = attachments.map((a) => imageLine(a.path));
    const full = [...lines, ...text ? [text] : []].join(" ");
    attachments.forEach(dropPreview);
    setAttachments([]);
    if (!full) return;
    let id = "";
    if (view === "chat" && chat.source !== "screen" && !full.startsWith("/")) {
      id = "pending-" + ++pendingSeq;
      const p = { pane: paneKey, at: Date.now(), want: squash(text || full), seen: new Set(chat.items.map((i) => i.id)), item: { id, role: "user", kind: "user", text: full, pending: true } };
      setPending((cur) => [...cur, p]);
      requestAnimationFrame(() => {
        var _a3;
        return (_a3 = list.current) == null ? void 0 : _a3.scrollToBottom();
      });
    }
    try {
      await transport.input(machine, pane, full);
    } catch (e) {
      setPending((cur) => cur.filter((p) => !id || p.item.id !== id && p.item.id !== id + "-late"));
      notSent(e);
      return;
    }
    await keys(["enter"]);
    (_a2 = list.current) == null ? void 0 : _a2.scrollToBottom();
  };
  const upload = async (files) => {
    setUploading(true);
    for (const f of files) {
      try {
        const r = await transport.upload(machine, pane, f);
        const preview = f.type.startsWith("image/") && typeof URL.createObjectURL === "function" ? URL.createObjectURL(f) : void 0;
        setAttachments((cur) => [...cur, { name: r.name || f.name, path: r.path, preview }]);
      } catch (e) {
        setToast({ text: `Not uploaded: ${e.message}`, bad: true });
      }
    }
    setUploading(false);
  };
  const fileHref = useMemo(() => (path, line) => transport.fileUrl(machine, pane, path, line), [transport, machine, pane]);
  const typing = online && canType;
  return /* @__PURE__ */ jsxs(
    "main",
    {
      className: "pane-app reader-" + readerClass(agent) + (dropping ? " dropping" : ""),
      onDragOver: (e) => {
        if (typing && e.dataTransfer.types.includes("Files")) {
          e.preventDefault();
          setDropping(true);
        }
      },
      onDragLeave: () => setDropping(false),
      onDrop: (e) => {
        e.preventDefault();
        setDropping(false);
        if (!typing) return;
        const f = [...e.dataTransfer.files].filter(isAttachable);
        if (f.length) void upload(f);
      },
      children: [
        /* @__PURE__ */ jsx(
          PaneHeader,
          {
            title,
            agent,
            session,
            status,
            statusText,
            cwd: info ? paneCwd(info) : void 0,
            view,
            onToggleView: () => onViewChange(view === "terminal" ? "chat" : "terminal"),
            leading,
            actions: renderActions == null ? void 0 : renderActions({ view, searchOpen, toggleSearch: () => setSearchOpen((o) => !o), agent, status, offline })
          }
        ),
        /* @__PURE__ */ jsxs("div", { className: "pane-body", children: [
          view === "chat" && /* @__PURE__ */ jsx(
            ChatView,
            {
              ref: list,
              items,
              loading: chat.loading,
              error: chat.error,
              blocked: chat.blocked,
              status,
              offline,
              fileHref,
              cwd: info ? paneCwd(info) : void 0,
              onNavigate,
              searchOpen,
              onSearchClose: () => setSearchOpen(false),
              onKeys: typing ? async (k) => {
                try {
                  await transport.keys(machine, pane, k);
                } catch (e) {
                  notSent(e);
                  throw e;
                }
                setTimeout(() => void chat.reload(), 400);
              } : void 0,
              onText: typing ? async (t) => {
                try {
                  await transport.input(machine, pane, t);
                } catch (e) {
                  notSent(e);
                  throw e;
                }
              } : void 0,
              footer: chat.offers.length > 0 && /* @__PURE__ */ jsx("div", { className: "files chat-col", "aria-label": "Files offered by the agent", children: chat.offers.map((o) => /* @__PURE__ */ jsxs("a", { className: "fcard", href: offerHref(o), download: o.name, children: [
                /* @__PURE__ */ jsx("span", { className: "ficon", children: /* @__PURE__ */ jsx(IconFile, {}) }),
                /* @__PURE__ */ jsxs("span", { className: "fmeta", children: [
                  /* @__PURE__ */ jsx("span", { className: "fname", children: o.name }),
                  o.size != null && /* @__PURE__ */ jsx("span", { className: "muted", children: sizeLabel(o.size) })
                ] })
              ] }, o.id)) })
            },
            machine + "/" + pane
          ),
          /* @__PURE__ */ jsx(Terminal, { ref: term, cols: chat.size.cols, rows: chat.size.rows, visible: view === "terminal" })
        ] }),
        toast && /* @__PURE__ */ jsx("div", { className: "toast" + (toast.bad ? " bad" : ""), role: "alert", onClick: () => setToast(null), children: toast.text }),
        offline ? /* @__PURE__ */ jsx("div", { className: "composer-wrap", children: /* @__PURE__ */ jsx("div", { className: "composer ro muted", children: offlineText }) }) : !canType ? /* @__PURE__ */ jsx("div", { className: "composer-wrap", children: /* @__PURE__ */ jsx("div", { className: "composer ro muted", children: readOnlyText }) }) : /* @__PURE__ */ jsx(
          Composer,
          {
            draftKey: machine + "/" + pane,
            storage: drafts,
            commands: info && isAgent(info) ? commands : [],
            terminal: view === "terminal",
            attachments,
            uploading,
            onRemoveAttachment: (a) => {
              dropPreview(a);
              setAttachments((c) => c.filter((x) => x !== a));
            },
            onFiles: (f) => void upload(f),
            onSend: send,
            onKey: (k) => void keys([k])
          },
          machine + "/" + pane
        )
      ]
    }
  );
}
const RECENT_SHOWN = 20;
const plainClick = (e) => e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;
const GitBadge = ({ ahead, behind }) => ahead || behind ? /* @__PURE__ */ jsxs("span", { className: "gitb", title: `${ahead ?? 0} ahead, ${behind ?? 0} behind`, children: [
  ahead ? /* @__PURE__ */ jsxs("span", { className: "up", children: [
    "↑",
    ahead
  ] }) : null,
  behind ? /* @__PURE__ */ jsxs("span", { className: "down", children: [
    "↓",
    behind
  ] }) : null
] }) : null;
const Hl = ({ text, words }) => words.length === 0 ? /* @__PURE__ */ jsx(Fragment, { children: text }) : /* @__PURE__ */ jsx(Fragment, { children: highlight(text, words).map((p, i) => p.hit ? /* @__PURE__ */ jsx("mark", { children: p.text }, i) : /* @__PURE__ */ jsx("span", { children: p.text }, i)) });
function Sidebar({ items, loaded = true, current, hrefFor, onOpen, filter: filterProp, onFilterChange, store = defaultStorage, renderGroupExtra, renderSubtitle, header, belowHeader, footer, empty, notice, searchKey = true }) {
  const [own, setOwn] = useState("");
  const filter = filterProp ?? own;
  const setFilter = (f) => {
    if (filterProp === void 0) setOwn(f);
    onFilterChange == null ? void 0 : onFilterChange(f);
  };
  const [showAll, setShowAll] = useState(() => store.get("showall") === "1");
  const [folded, setFolded] = useState(() => new Set((store.get("folded") ?? "").split("\n").filter(Boolean)));
  const [recent, setRecent] = useState(() => parseRecent(store.get("recent")));
  const [tab, setTabState] = useState(() => store.get("tab") === "recent" ? "recent" : "all");
  const [picked, setPicked] = useState(() => parseKinds(store.get("kinds")));
  const pick = (n) => {
    setPicked(n);
    store.set("kinds", [...n].join("\n") || null);
  };
  const togglePick = (k) => {
    const n = new Set(picked);
    if (!n.delete(k)) n.add(k);
    pick(n);
  };
  const snap = () => Object.entries(parseRecent(store.get("recent"))).sort((a, b) => b[1] - a[1]).map(([k]) => k);
  const [snapshot, setSnapshot] = useState(snap);
  const setTab = (t) => {
    if (t === tab) return;
    if (t === "recent") setSnapshot(snap());
    setTabState(t);
    store.set("tab", t === "recent" ? "recent" : null);
  };
  const listRef = useRef(null);
  const saveTimer = useRef();
  const firstShow = useRef(true);
  const search = useRef(null);
  const touch = (m, p) => setRecent((prev) => {
    const n = touchRecent(prev, m, p);
    store.set("recent", serializeRecent(n));
    return n;
  });
  useEffect(() => {
    if (current) touch(current.machine, current.pane);
  }, [current == null ? void 0 : current.machine, current == null ? void 0 : current.pane]);
  useEffect(() => {
    if (!searchKey) return;
    const k = (e) => {
      var _a;
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        (_a = search.current) == null ? void 0 : _a.focus();
      }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [searchKey]);
  const plain = useMemo(() => items.filter((i) => !hasHierarchy(i.tree)), [items]);
  const rows = useMemo(() => plain.filter((i) => i.machine.online).flatMap(({ machine, tree }) => ((tree == null ? void 0 : tree.panes) ?? []).map((pane) => ({ machineId: machine.id, machineName: machine.name, pane, session: workspaceLabel(tree, pane.workspace_id) }))), [plain]);
  const kinds = useMemo(() => new Set([...picked].filter((k) => showAll || k !== "shell")), [picked, showAll]);
  const hier = useMemo(() => buildHierarchy(items, filter, showAll, kinds), [items, filter, showAll, kinds]);
  const groups = useMemo(() => groupRows(rows, filter, showAll, kinds), [rows, filter, showAll, kinds]);
  const chips = useMemo(() => {
    const all = [...buildHierarchy(items, "", showAll).flat, ...groupRows(rows, "", showAll).flatMap((g) => g.rows)];
    const n = /* @__PURE__ */ new Map();
    const needs = /* @__PURE__ */ new Set();
    for (const r of all) {
      const k = agentKind(r.pane);
      n.set(k, (n.get(k) ?? 0) + 1);
      if (paneStatus(r.pane) === "blocked") needs.add(k);
    }
    if (!items.length || n.size < 2 && !kinds.size) return [];
    return AGENT_KINDS.filter((k) => n.has(k.kind) || kinds.has(k.kind)).map((k) => ({ ...k, n: n.get(k.kind) ?? 0, need: needs.has(k.kind) }));
  }, [items, rows, showAll, kinds]);
  const words = useMemo(() => filter.split(/\s+/).filter(Boolean), [filter]);
  const recentRows = useMemo(() => {
    const byKey = /* @__PURE__ */ new Map();
    for (const r of [...hier.flat, ...groups.flatMap((g) => g.rows)]) byKey.set(recentKey(r.machineId, r.pane.pane_id), r);
    const hit = (r) => words.length === 0 || rowScore(r, words) > 0;
    return snapshot.flatMap((k) => byKey.get(k) ?? []).filter(hit).slice(0, RECENT_SHOWN);
  }, [hier, groups, snapshot, words]);
  const hasItems = items.length > 0;
  useLayoutEffect(() => {
    const el = listRef.current;
    if (!el || !hasItems) return;
    const saved = Number(store.get("scroll:" + tab));
    if (saved > 0) el.scrollTop = saved;
    if (firstShow.current) {
      firstShow.current = false;
      const cur = el.querySelector(".ent.cur");
      if (cur && cur.scrollIntoView) {
        const a = cur.getBoundingClientRect(), b = el.getBoundingClientRect();
        if (b.height > 0 && (a.top < b.top || a.bottom > b.bottom)) cur.scrollIntoView({ block: "nearest" });
      }
    }
  }, [tab, hasItems]);
  const onScroll = () => {
    clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(() => {
      if (listRef.current) store.set("scroll:" + tab, String(Math.round(listRef.current.scrollTop)));
    }, 150);
  };
  const offline = items.filter((i) => !i.machine.online);
  const narrowed = kinds.size > 0 && hasItems;
  const waiting = items.some((i) => i.machine.online && !i.tree);
  const named = AGENT_KINDS.filter((k) => k.kind !== "shell" && kinds.has(k.kind)).map((k) => k.kind === "other" ? "other" : k.label).join(" or ");
  const pickedText = [named && `${named} agents`, kinds.has("shell") && "shells"].filter(Boolean).join(" or ");
  const notes = items.filter((i) => i.machine.online).flatMap((i) => {
    const text = machineNote(i, showAll);
    return text ? [{ id: i.machine.id, text }] : [];
  });
  const fold = (k) => {
    const n = new Set(folded);
    if (!n.delete(k)) n.add(k);
    setFolded(n);
    store.set("folded", [...n].join("\n"));
  };
  const click = (m, p) => (e) => {
    if (p) touch(m, p);
    if (!onOpen || !plainClick(e)) return;
    e.preventDefault();
    onOpen(m, p, e);
  };
  const onSearchKey = (e) => {
    var _a;
    if (e.key === "Escape" && filter) {
      e.preventDefault();
      setFilter("");
      return;
    }
    const top = tab === "recent" ? recentRows[0] : hier.flat[0] ?? ((_a = groups[0]) == null ? void 0 : _a.rows[0]);
    if (e.key !== "Enter" || !top) return;
    e.preventDefault();
    touch(top.machineId, top.pane.pane_id);
    if (onOpen) onOpen(top.machineId, top.pane.pane_id, e);
    else {
      const h = hrefFor == null ? void 0 : hrefFor(top.machineId, top.pane.pane_id);
      if (h) window.location.assign(h);
    }
  };
  const entry = (r, tl, depth, ws, pre = "", recentRow = false) => {
    const st = paneStatus(r.pane);
    const agent = paneAgent(r.pane);
    const cur = (current == null ? void 0 : current.machine) === r.machineId && (current == null ? void 0 : current.pane) === r.pane.pane_id;
    if (recentRow) pre = [items.filter((i) => i.machine.online).length > 1 ? r.machineName : "", r.session, r.workspace].filter((x, i, a) => x && a.indexOf(x) === i).join(" · ");
    const compact = !!ws || recentRow || ws === void 0 && !!pre;
    const nMachines = items.filter((i) => i.machine.online).length;
    const title = displayName(r.pane);
    const subParts = ws || recentRow ? [] : [
      agent && !title.toLowerCase().includes(agent.toLowerCase()) ? agent.toLowerCase() : "",
      nMachines > 1 ? r.machineName : "",
      r.session && r.session !== folderName(paneCwd(r.pane)) && r.session !== title && r.session !== r.machineName ? r.session : ""
    ].filter(Boolean);
    const sub = renderSubtitle ? renderSubtitle(r) : subParts.join(" · ");
    const tip = ws ? [pre, pre ? ws.branch : "", agent == null ? void 0 : agent.toLowerCase(), st === "blocked" ? "needs you" : "", paneCwd(r.pane)].filter(Boolean).join(" · ") : paneCwd(r.pane);
    return /* @__PURE__ */ jsxs(
      "a",
      {
        "data-machine": r.machineId,
        "data-pane": r.pane.pane_id,
        href: hrefFor == null ? void 0 : hrefFor(r.machineId, r.pane.pane_id),
        className: "ent" + (compact ? " c" : "") + (cur ? " cur" : "") + (depth ? " nest" : ""),
        title: tip,
        style: depth ? { marginLeft: depth * 12 } : void 0,
        onClick: click(r.machineId, r.pane.pane_id),
        "aria-current": cur ? "page" : void 0,
        children: [
          /* @__PURE__ */ jsx("span", { className: "dot dot-" + (st || "none"), "aria-hidden": "true" }),
          /* @__PURE__ */ jsx("span", { className: "badge-a", "data-agent": agentKey(agent), "aria-hidden": "true", children: agentIcon(agent) }),
          /* @__PURE__ */ jsxs("span", { className: "ent-title", children: [
            compact && pre && /* @__PURE__ */ jsx("span", { className: "ws-pre", children: /* @__PURE__ */ jsx(Hl, { text: pre, words }) }),
            /* @__PURE__ */ jsx(Hl, { text: displayName(r.pane), words })
          ] }),
          st === "blocked" ? /* @__PURE__ */ jsx("span", { className: "ent-time needs", children: "needs you" }) : ws && pre ? /* @__PURE__ */ jsx(GitBadge, { ahead: ws.ahead, behind: ws.behind }) : /* @__PURE__ */ jsx("span", { className: "ent-time" }),
          !compact && sub && /* @__PURE__ */ jsx("span", { className: "ent-sub", children: sub })
        ]
      },
      (recentRow ? "r:" : "") + r.machineId + "/" + r.pane.pane_id
    );
  };
  const workspace = (w, mid, depth, linked, ctx) => {
    if (w.rows.length === 0 && w.trees.length === 1) return workspace(w.trees[0], mid, depth, true, [...ctx, w.label]);
    if (w.rows.length === 1 && w.trees.length === 0) return entry(w.rows[0], linked ? "└─" : "", depth, w, [...ctx, w.label].join(" · "));
    const k = `w:${mid}/${w.id}`;
    const open = !folded.has(k);
    return /* @__PURE__ */ jsxs("div", { className: "ws", children: [
      /* @__PURE__ */ jsxs("button", { type: "button", className: "proj-head ws-head" + (w.linked ? " linked" : "") + (depth ? " nest" : ""), style: { paddingLeft: 8 + depth * 12 }, "aria-expanded": open, onClick: () => fold(k), title: [...ctx, w.label, w.branch].filter(Boolean).join(" · "), children: [
        /* @__PURE__ */ jsx("span", { className: "chev", children: open ? "▾" : "▸" }),
        ctx.length > 0 && /* @__PURE__ */ jsx("span", { className: "ws-pre", children: ctx.join(" · ") }),
        /* @__PURE__ */ jsx("span", { className: "proj-name", children: /* @__PURE__ */ jsx(Hl, { text: w.label, words }) }),
        w.branch && w.branch !== w.label && /* @__PURE__ */ jsx("span", { className: "branch", children: /* @__PURE__ */ jsx(Hl, { text: w.branch, words }) }),
        /* @__PURE__ */ jsx(GitBadge, { ahead: w.ahead, behind: w.behind }),
        /* @__PURE__ */ jsx("span", { className: "proj-n", children: w.count })
      ] }),
      open && w.rows.map((r) => entry(r, "", depth + 1, w)),
      open && w.trees.map((t) => workspace(t, mid, depth + 1, true, []))
    ] }, k);
  };
  const showMachines = hier.machines.length > 1 || groups.length > 0;
  const sessionCount = hier.machines.reduce((a, m) => a + m.sessions.length, 0);
  return /* @__PURE__ */ jsxs("aside", { className: "side", "aria-label": "Agents", children: [
    header && /* @__PURE__ */ jsx("div", { className: "side-head", children: header }),
    belowHeader && /* @__PURE__ */ jsx("div", { className: "side-below", children: belowHeader }),
    /* @__PURE__ */ jsxs("div", { className: "side-search", children: [
      /* @__PURE__ */ jsx("input", { ref: search, type: "search", placeholder: "Search agents", "aria-label": "Search agents", value: filter, onChange: (e) => setFilter(e.target.value), onKeyDown: onSearchKey }),
      searchKey && /* @__PURE__ */ jsx("kbd", { children: /Mac|iP(hone|ad|od)/.test(navigator.platform) ? "⌘K" : "Ctrl K" })
    ] }),
    /* @__PURE__ */ jsx("div", { className: "side-tabs", role: "tablist", "aria-label": "Agent list", children: ["all", "recent"].map((t) => /* @__PURE__ */ jsx("button", { type: "button", role: "tab", className: "side-tab", "aria-selected": tab === t, onClick: () => setTab(t), children: t === "all" ? "All" : "Recent" }, t)) }),
    chips.length > 0 && /* @__PURE__ */ jsxs("div", { className: "kinds" + (kinds.size ? " on" : ""), role: "group", "aria-label": "Filter by agent", children: [
      chips.map((c) => /* @__PURE__ */ jsxs("button", { type: "button", className: "kchip", "aria-pressed": kinds.has(c.kind), "aria-label": `${c.label}, ${c.n}${c.need ? ", needs you" : ""}`, onClick: () => togglePick(c.kind), children: [
        /* @__PURE__ */ jsx("span", { className: "badge-a", "data-agent": c.kind, "aria-hidden": "true", children: c.icon }),
        c.label,
        " ",
        /* @__PURE__ */ jsx("span", { className: "n", children: c.n }),
        c.need && /* @__PURE__ */ jsx("span", { className: "need", title: "needs you" })
      ] }, c.kind)),
      kinds.size > 0 && /* @__PURE__ */ jsx("button", { type: "button", className: "kclear", onClick: () => pick(/* @__PURE__ */ new Set()), children: "Clear" })
    ] }),
    /* @__PURE__ */ jsxs("nav", { className: "side-list", "aria-label": "Panes", ref: listRef, onScroll, children: [
      notice,
      !loaded && items.length === 0 && !notice && /* @__PURE__ */ jsx("p", { className: "empty pad", role: "status", children: "Loading agents…" }),
      tab === "all" && !filter && notes.map((n) => /* @__PURE__ */ jsx("p", { className: "empty pad", role: "status", children: n.text }, "n:" + n.id)),
      tab === "all" && loaded && items.length === 0 && (empty ?? /* @__PURE__ */ jsx("p", { className: "empty pad", children: "No machines are linked yet." })),
      tab === "recent" && /* @__PURE__ */ jsxs("section", { className: "proj recent", "aria-label": "Recent", children: [
        recentRows.map((r) => entry(r, "", 0, void 0, "", true)),
        recentRows.length === 0 && /* @__PURE__ */ jsx("p", { className: "empty pad", children: filter ? "No match." : narrowed ? `No recently opened ${pickedText}.` : "Nothing opened yet." })
      ] }),
      tab === "all" && hier.machines.map((m) => {
        const mk = `m:${m.id}`;
        const chain = m.sessions.length === 1 && m.sessions[0].workspaces.length === 1;
        const mHead = showMachines && !chain;
        const mopen = !mHead || !folded.has(mk);
        const base = mHead ? 1 : 0;
        return /* @__PURE__ */ jsxs("section", { className: "proj hier", children: [
          mHead && /* @__PURE__ */ jsxs("button", { type: "button", className: "proj-head machine-head", "aria-expanded": mopen, onClick: () => fold(mk), children: [
            /* @__PURE__ */ jsx("span", { className: "chev", children: mopen ? "▾" : "▸" }),
            /* @__PURE__ */ jsx("span", { className: "proj-name", children: /* @__PURE__ */ jsx(Hl, { text: m.name, words }) }),
            /* @__PURE__ */ jsx("span", { className: "proj-n", children: m.count })
          ] }),
          mopen && m.sessions.map((s2) => {
            const sk = `s:${s2.key}`;
            const sHead = m.sessions.length > 1 && s2.workspaces.length > 1;
            const sopen = !sHead || !folded.has(sk);
            const ctx = [...showMachines && chain ? [m.name] : [], ...!sHead && sessionCount > 1 && s2.name !== "default" ? [s2.name] : []];
            return /* @__PURE__ */ jsxs("div", { className: "sess", children: [
              sHead && /* @__PURE__ */ jsxs("button", { type: "button", className: "proj-head sess-head", style: { paddingLeft: 8 + base * 12 }, "aria-expanded": sopen, onClick: () => fold(sk), children: [
                /* @__PURE__ */ jsx("span", { className: "chev", children: sopen ? "▾" : "▸" }),
                /* @__PURE__ */ jsx("span", { className: "proj-name", children: /* @__PURE__ */ jsx(Hl, { text: s2.name, words }) }),
                /* @__PURE__ */ jsx("span", { className: "proj-n", children: s2.count })
              ] }),
              sopen && s2.workspaces.map((w) => workspace(w, m.id, base + (sHead ? 1 : 0), false, ctx))
            ] }, sk);
          })
        ] }, mk);
      }),
      tab === "all" && groups.map((g) => {
        const open = !folded.has(g.key);
        if (g.rows.length === 1 && !renderGroupExtra) return /* @__PURE__ */ jsx("section", { className: "proj single", children: entry(g.rows[0], "", 0, void 0, g.name) }, g.key);
        return /* @__PURE__ */ jsxs("section", { className: "proj", children: [
          /* @__PURE__ */ jsxs("button", { type: "button", className: "proj-head", title: g.path, "aria-expanded": open, onClick: () => fold(g.key), children: [
            /* @__PURE__ */ jsx("span", { className: "chev", children: open ? "▾" : "▸" }),
            /* @__PURE__ */ jsx("span", { className: "proj-name", children: /* @__PURE__ */ jsx(Hl, { text: g.name, words }) }),
            /* @__PURE__ */ jsx("span", { className: "proj-n", children: g.rows.length }),
            renderGroupExtra == null ? void 0 : renderGroupExtra(g)
          ] }),
          open && g.rows.map((r) => entry(r, "", 0))
        ] }, g.key);
      }),
      tab === "all" && (filter || narrowed && !waiting) && groups.length === 0 && hier.machines.length === 0 && /* @__PURE__ */ jsx("p", { className: "empty pad", children: filter ? "No match." : `No ${pickedText} are running.` }),
      tab === "all" && offline.length > 0 && !filter && !kinds.size && /* @__PURE__ */ jsxs("section", { className: "proj", children: [
        /* @__PURE__ */ jsx("div", { className: "proj-head static", children: /* @__PURE__ */ jsx("span", { className: "proj-name", children: "Offline machines" }) }),
        offline.map(({ machine }) => /* @__PURE__ */ jsxs("a", { href: hrefFor == null ? void 0 : hrefFor(machine.id), className: "ent off", onClick: click(machine.id), children: [
          /* @__PURE__ */ jsx("span", { className: "dot dot-none" }),
          /* @__PURE__ */ jsx("span", { className: "ent-title", children: machine.name || machine.id }),
          /* @__PURE__ */ jsx("span", {})
        ] }, machine.id))
      ] })
    ] }),
    /* @__PURE__ */ jsxs("div", { className: "side-foot", children: [
      /* @__PURE__ */ jsxs("label", { className: "toggle", children: [
        /* @__PURE__ */ jsx("input", { type: "checkbox", checked: showAll, onChange: (e) => {
          setShowAll(e.target.checked);
          store.set("showall", e.target.checked ? "1" : null);
        } }),
        " Show all panes"
      ] }),
      footer
    ] })
  ] });
}
export {
  AGENT_KINDS,
  ATTACH_ACCEPT,
  ChatRow,
  ChatView,
  ChoiceBar,
  Composer,
  CwdCtx,
  FileHrefCtx,
  HubPane,
  IconBack,
  IconChat,
  IconFile,
  IconMore,
  IconPlus,
  IconSidebar,
  IconTerminal,
  IconUp,
  OpenCtx,
  PaneHeader,
  Sidebar,
  Terminal,
  TransportError,
  VirtualList,
  agentIcon,
  agentKey,
  agentKind,
  atBottom,
  backoff,
  buildHierarchy,
  buildRows,
  callVerb,
  choiceKeys,
  clearChatCache,
  computeWindow,
  connectSSE,
  decodeBase64,
  defaultStorage,
  diffTotals,
  displayName,
  folderName,
  groupPhrase,
  groupRows,
  hasHierarchy,
  highlight,
  httpTransport,
  isAgent,
  isAttachable,
  matchScore,
  matches,
  memoryStorage,
  mergeItems,
  offsets,
  opIcon,
  pairCalls,
  paneAgent,
  paneCwd,
  paneId,
  paneStatus,
  parseKinds,
  parseRecent,
  phrase,
  plainWorkspaceLabel,
  recentKey,
  relPath,
  rowScore,
  serializeRecent,
  slashMatches,
  statusRank,
  stripTags,
  toolIcon,
  touchRecent,
  useChat,
  verb,
  webStorage,
  workspaceLabel
};
//# sourceMappingURL=index.js.map
