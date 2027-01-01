import type { MachineTree, PaneInfo, Tree } from './types';

export const paneId = (p: PaneInfo) => p.pane_id;
export const paneCwd = (p: PaneInfo) => p.foreground_cwd || p.cwd || '';
export const paneAgent = (p: PaneInfo) => p.display_agent || p.agent || '';
export const paneStatus = (p: PaneInfo) => (p.agent_status && p.agent_status !== 'unknown' ? p.agent_status : '');
export const isAgent = (p: PaneInfo) => paneAgent(p).length > 0 || paneStatus(p) !== '';

export function agentKey(agent: string): 'claude' | 'devin' | 'codex' | 'opencode' | 'agy' | 'karya' | 'shell' | 'other' {
  const a = agent.toLowerCase();
  return a.includes('claude') ? 'claude' : a.includes('devin') ? 'devin' : a.includes('codex') ? 'codex'
    : a.includes('opencode') ? 'opencode' : /\bagy\b/.test(a) || a.includes('antigravity') ? 'agy'
    : /\bkarya\b/.test(a) ? 'karya' : a === '' ? 'shell' : 'other';
}
export function agentIcon(agent: string): string {
  switch (agentKey(agent)) {
    case 'claude': return '✻';
    case 'devin': return '◆';
    case 'codex': return '◎';
    case 'opencode': return '◇';
    case 'agy': return '✦';
    case 'karya': return '▣';
    case 'shell': return '$';
    default: return agent ? agent[0].toUpperCase() : '•';
  }
}

export type AgentKind = ReturnType<typeof agentKey>;

/** The sidebar's filter chips, in this order. The glyphs of 'other' and 'shell' are their own: agentIcon wants an agent name. */
export const AGENT_KINDS: ReadonlyArray<{ kind: AgentKind; label: string; icon: string }> = [
  { kind: 'claude', label: 'Claude', icon: '✻' }, { kind: 'codex', label: 'Codex', icon: '◎' }, { kind: 'opencode', label: 'OpenCode', icon: '◇' },
  { kind: 'agy', label: 'agy', icon: '✦' }, { kind: 'karya', label: 'Karya', icon: '▣' }, { kind: 'devin', label: 'Devin', icon: '◆' },
  { kind: 'other', label: 'Other', icon: '•' }, { kind: 'shell', label: 'Shell', icon: '$' },
];

/** A pane's filter kind. An agent that only reports a status has no name: it is 'other', not a shell. */
export function agentKind(p: PaneInfo): AgentKind {
  const k = agentKey(paneAgent(p));
  return k === 'shell' && isAgent(p) ? 'other' : k;
}

/** The stored pick (one kind per line); unknown names are ignored. */
export function parseKinds(raw: string | null): Set<AgentKind> {
  const saved = (raw ?? '').split('\n');
  return new Set(AGENT_KINDS.map((k) => k.kind).filter((k) => saved.includes(k)));
}

const ofKind = (p: PaneInfo, kinds?: ReadonlySet<AgentKind>) => !kinds?.size || kinds.has(agentKind(p));

export function folderName(cwd?: string): string {
  const s = (cwd ?? '').trim().replace(/\/+$/, '');
  if (s === '' || s === '~' || /^\/(Users|home)\/[^/]+$/.test(s)) return '~';
  return s.slice(s.lastIndexOf('/') + 1);
}

/** The pane's own name; else "agent · folder"; never a raw pane id when anything better exists. */
export function displayName(p: PaneInfo): string {
  const title = (p.label || p.title || p.terminal_title_stripped || p.pane_id || '').replace(/^[✳✻✽✶·*⠂⠐ ]+/, '')
    .replace(/^⚑ \d+ needs? you(?: · |$)/, '').replace(/^Antigravity CLI(?: · |$)/, '') // agy's title: the state shows elsewhere
    .replace(/^(?:\S )?Karya · (?=.)/, '');
  const agent = paneAgent(p);
  const cwd = paneCwd(p);
  const raw = title === '' || title === p.pane_id || /^w?\d+[:/]p?\d+$/.test(title) || title.toLowerCase() === agent.toLowerCase() || title === cwd ||
    ['zsh', 'bash', 'sh', 'fish'].includes(title) || /^(?:[\w.-]+@[\w.-]+:)?(?:~|\.{0,2})?\//.test(title);
  if (!raw) return title;
  const folder = cwd.replace(/\/+$/, '') ? cwd.replace(/\/+$/, '').split('/').pop() ?? '' : '';
  if (agent) return folder ? `${agent} · ${folder}` : agent;
  return folder || title || p.pane_id;
}

export function workspaceLabel(t: Tree | undefined, id?: string): string {
  const w = t?.workspaces?.find((x) => x.workspace_id === id);
  return w ? w.label || `workspace ${w.number ?? ''}`.trim() : id ?? '';
}

export const statusRank = (s: string) => (s === 'blocked' ? 3 : s === 'working' ? 2 : s === 'idle' ? 1 : 0);

/** `workspace` and `branch` are set for rows of a machine that sends the hierarchy fields (they are searched too). */
export interface Row { machineId: string; machineName: string; pane: PaneInfo; session: string; workspace?: string; branch?: string }
export interface Group { key: string; name: string; path: string; rows: Row[] }

/** Every word (AND) must appear in the pane's name, agent, status, folder, full path, session or machine. */
export function matches(r: Row, words: string[]): boolean {
  if (!words.length) return true;
  const p = r.pane;
  const hay = `${r.machineName} ${r.session} ${displayName(p)} ${p.title ?? ''} ${paneAgent(p)} ${paneStatus(p)} ${paneCwd(p)} ${folderName(paneCwd(p))} ${p.pane_id}`.toLowerCase();
  return words.every((w) => hay.includes(w.toLowerCase()));
}

/** Match quality of one word in a text: exact 1000, prefix 800, word prefix 700, substring 500, fuzzy (in-order letters) 100-300; 0 = none. */
export function matchScore(text: string, word: string, fuzzy = true): number {
  const t = text.toLowerCase(), w = word.toLowerCase();
  if (!w || !t) return 0;
  if (t === w) return 1000;
  if (t.startsWith(w)) return 800;
  const at = t.indexOf(w);
  if (at > 0) return /[\s/_.:-]/.test(t[at - 1]) ? 700 : 500;
  if (!fuzzy || w.length < 3) return 0;
  let j = 0, gaps = 0, last = -1;
  for (let k = 0; k < t.length && j < w.length; k++) if (t[k] === w[j]) { if (last >= 0 && k > last + 1) gaps++; last = k; j++; }
  return j === w.length ? Math.max(100, 300 - gaps * 40 - (t.length - w.length)) : 0;
}

/** Fields a word is searched in, best-weighted first: the visible name and folder count most; the rest only match by substring. */
function fields(r: Row): Array<[string, number, boolean]> {
  const p = r.pane;
  return [
    [displayName(p), 1, true], [folderName(paneCwd(p)), 0.9, true], [paneAgent(p), 0.6, false],
    [r.workspace ?? '', 0.7, true], [r.branch ?? '', 0.5, false],
    [r.session, 0.5, false], [r.machineName, 0.5, false], [paneStatus(p), 0.4, false], [p.title ?? '', 0.4, false], [paneCwd(p), 0.3, false], [p.pane_id, 0.2, false],
  ];
}

/** Rank of a row for the search words (every word must match somewhere; the weakest word decides, the rest add a little). 0 = no match. */
export function rowScore(r: Row, words: string[]): number {
  if (!words.length) return 1;
  const fs = fields(r);
  const per = words.map((w) => Math.max(0, ...fs.map(([t, k, fz]) => matchScore(t, w, fz) * k)));
  if (per.some((x) => x === 0)) return 0;
  return Math.min(...per) + per.reduce((a, b) => a + b, 0) / (per.length * 100);
}

/** Pieces of text with the matched parts flagged, for <mark>. Every word is highlighted where it occurs as a substring. */
export function highlight(text: string, words: string[]): Array<{ text: string; hit: boolean }> {
  const lower = text.toLowerCase();
  const on = new Array<boolean>(text.length).fill(false);
  for (const w of words.map((x) => x.toLowerCase()).filter(Boolean)) {
    for (let at = lower.indexOf(w); at >= 0; at = lower.indexOf(w, at + w.length)) for (let k = at; k < at + w.length; k++) on[k] = true;
  }
  const out: Array<{ text: string; hit: boolean }> = [];
  for (let k = 0; k < text.length; k++) {
    if (out.length && out[out.length - 1].hit === on[k]) out[out.length - 1].text += text[k];
    else out.push({ text: text[k], hit: on[k] });
  }
  return out;
}

/** Recently touched agents: key "machine/pane" -> unix ms. Kept small in the Storage ("recent"). */
export const recentKey = (machine: string, pane: string) => `${machine}/${pane}`;
export const RECENT_MAX = 40;
export function parseRecent(raw: string | null): Record<string, number> {
  const out: Record<string, number> = {};
  for (const line of (raw ?? '').split('\n')) {
    const [k, t] = line.split('\t');
    if (k && Number(t) > 0) out[k] = Number(t);
  }
  return out;
}
export function touchRecent(prev: Record<string, number>, machine: string, pane: string, now = Date.now()): Record<string, number> {
  const all = { ...prev, [recentKey(machine, pane)]: now };
  return Object.fromEntries(Object.entries(all).sort((a, b) => b[1] - a[1]).slice(0, RECENT_MAX));
}
export const serializeRecent = (r: Record<string, number>) => Object.entries(r).map(([k, t]) => `${k}\t${t}`).join('\n');

/**
 * Sidebar grouping: by project folder. With a search: best match first (groups ranked by their best row; a matching row always keeps its group).
 * Without: the machine's own order, unchanged (opening an agent never reorders it; recents live in their own section).
 * `kinds` keeps only those kinds of agent; empty or omitted keeps all.
 */
export function groupRows(rows: Row[], filter: string, showAll: boolean, kinds?: ReadonlySet<AgentKind>): Group[] {
  const words = filter.split(/\s+/).filter(Boolean);
  const scored = rows.filter((r) => (showAll || isAgent(r.pane)) && ofKind(r.pane, kinds)).map((r) => ({ r, s: rowScore(r, words) })).filter((x) => x.s > 0);
  const by = new Map<string, typeof scored>();
  for (const x of scored) {
    const k = folderName(paneCwd(x.r.pane));
    by.set(k, [...(by.get(k) ?? []), x]);
  }
  const rowOrder = (a: { r: Row; s: number }, b: { r: Row; s: number }) => b.s - a.s; // stable: ties keep the natural order
  const groups = [...by.entries()].map(([key, xs]) => {
    const sorted = xs.slice().sort(rowOrder);
    return { key, name: key, path: paneCwd(sorted[0].r.pane), rows: sorted.map((x) => x.r), best: sorted[0].s };
  });
  groups.sort((a, b) => b.best - a.best);
  return groups.map(({ key, name, path, rows }) => ({ key, name, path, rows }));
}

// ---- Hierarchy: machine > session > workspace (repo) > its linked worktrees > agents -------------------------------------------

/** One workspace in the tree; `trees` are its linked git worktrees (only on a main checkout). */
export interface WsNode { id: string; label: string; branch?: string; ahead?: number; behind?: number; linked: boolean; rows: Row[]; trees: WsNode[]; count: number }
export interface SessionNode { key: string; name: string; workspaces: WsNode[]; count: number }
export interface MachineNode { id: string; name: string; sessions: SessionNode[]; count: number }

/** True when the machine sent the hierarchy fields (`session` or `worktree_of`); older machines do not and keep the folder grouping. */
export const hasHierarchy = (t?: Tree): boolean => !!t?.workspaces?.some((w) => w.session !== undefined || w.worktree_of !== undefined);

/** A workspace label without the "<session> · " prefix a machine puts on other sessions' workspaces. */
export function plainWorkspaceLabel(label: string | undefined, session: string, number?: number): string {
  const l = (label ?? '').trim();
  const cut = l.startsWith(session + ' · ') ? l.slice(session.length + 3) : l;
  return cut || `workspace ${number ?? ''}`.trim();
}

interface Stat { best: number }
const better = (a: Stat, b: Stat) => b.best - a.best; // Array.sort is stable: ties keep the machine's natural order

/**
 * The machine > session > workspace > worktree > agent tree for machines that send the hierarchy fields.
 * A matching agent keeps every ancestor (workspace, its main repo, session, machine). Ordered like `groupRows`:
 * best match first, else the machine's natural order; a main checkout always stays above its own worktrees.
 */
export function buildHierarchy(items: MachineTree[], filter: string, showAll: boolean, kinds?: ReadonlySet<AgentKind>): { machines: MachineNode[]; flat: Row[] } {
  const words = filter.split(/\s+/).filter(Boolean);
  const rowStat = (_r: Row, s: number): Stat => ({ best: s });
  const stats = new Map<object, Stat>();
  const merge = (xs: Stat[], _name: string): Stat => ({ best: Math.max(0, ...xs.map((x) => x.best)) });
  const machines: MachineNode[] = [];
  for (const { machine, tree } of items) {
    if (!machine.online || !hasHierarchy(tree)) continue;
    const wss = tree?.workspaces ?? [];
    const nodes = new Map<string, WsNode & { session: string; parent?: string }>();
    for (const w of wss) {
      const session = w.session ?? 'default';
      nodes.set(w.workspace_id, {
        id: w.workspace_id, label: plainWorkspaceLabel(w.label, session, w.number), branch: w.branch, ahead: w.ahead, behind: w.behind,
        linked: !!w.worktree_of, rows: [], trees: [], count: 0, session, parent: w.worktree_of,
      });
    }
    for (const pane of tree?.panes ?? []) {
      if ((!showAll && !isAgent(pane)) || !ofKind(pane, kinds)) continue;
      const n = nodes.get(pane.workspace_id ?? '');
      if (!n) continue;
      const row: Row = { machineId: machine.id, machineName: machine.name, pane, session: n.session, workspace: n.label, branch: n.branch };
      const sc = rowScore(row, words);
      if (sc > 0) { n.rows.push(row); stats.set(row, rowStat(row, sc)); }
    }
    const byRow = (a: Row, b: Row) => better(stats.get(a)!, stats.get(b)!);
    // Attach linked worktrees to their main checkout when it is in the same session; else they stand alone.
    const tops = new Map<string, Array<WsNode & { session: string }>>();
    for (const n of nodes.values()) {
      const parent = n.parent ? nodes.get(n.parent) : undefined;
      if (parent && parent.session === n.session && parent !== n) parent.trees.push(n);
      else tops.set(n.session, [...(tops.get(n.session) ?? []), n]);
    }
    const stat = (n: WsNode): Stat => {
      n.rows.sort(byRow);
      n.trees = n.trees.filter((t) => t.rows.length > 0);
      const st = merge([...n.rows.map((r) => stats.get(r)!), ...n.trees.map((t) => stats.get(t)!)], n.label);
      n.trees.sort((a, b) => better(stats.get(a)!, stats.get(b)!));
      n.count = n.rows.length + n.trees.reduce((a, t) => a + t.count, 0);
      stats.set(n, st);
      return st;
    };
    for (const n of nodes.values()) if (n.trees.length === 0) stat(n);
    for (const n of nodes.values()) if (n.trees.length > 0) stat(n);
    const sessions: SessionNode[] = [];
    for (const [name, list] of tops) {
      const live = list.filter((n) => n.count > 0);
      if (live.length === 0) continue;
      live.sort((a, b) => better(stats.get(a)!, stats.get(b)!));
      const node: SessionNode = { key: `${machine.id}/${name}`, name, workspaces: live, count: live.reduce((a, n) => a + n.count, 0) };
      stats.set(node, merge(live.map((n) => stats.get(n)!), name));
      sessions.push(node);
    }
    if (sessions.length === 0) continue;
    sessions.sort((a, b) => better(stats.get(a)!, stats.get(b)!));
    const mn: MachineNode = { id: machine.id, name: machine.name || machine.id, sessions, count: sessions.reduce((a, s) => a + s.count, 0) };
    stats.set(mn, merge(sessions.map((s) => stats.get(s)!), mn.name));
    machines.push(mn);
  }
  machines.sort((a, b) => better(stats.get(a)!, stats.get(b)!));
  const flat: Row[] = [];
  const walk = (n: WsNode) => { flat.push(...n.rows); n.trees.forEach(walk); };
  for (const m of machines) for (const s of m.sessions) s.workspaces.forEach(walk);
  return { machines, flat };
}

/** Why an online machine shows no agents, or that its list may be old; undefined when there is nothing to say. */
export function machineNote({ machine, tree, loading, error }: MachineTree, showAll = false): string | undefined {
  const name = machine.name || machine.id;
  const panes = tree?.panes ?? [];
  const shown = panes.filter((p) => showAll || isAgent(p)).length;
  if (shown > 0) return error ? `${name} is not answering. This list may be out of date.` : undefined;
  if (loading) return `Loading the agents on ${name}…`;
  if (error) return `${name} is linked but has not sent its agents yet. Trying again…`;
  if ((tree as { error?: unknown } | undefined)?.error) return `No klark session is answering on ${name}. Start klark there.`;
  const others = panes.length;
  return others > 0
    ? `No agents are running on ${name}. Turn on "Show all panes" to see its ${others} other pane${others === 1 ? '' : 's'}.`
    : `No agents are running on ${name}.`;
}
