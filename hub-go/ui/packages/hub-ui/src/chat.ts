import type { ChatItem } from './types';

export interface ChatRowModel { key: string; kind: 'user' | 'text' | 'tools' | 'block' | 'ask'; items: ChatItem[]; stamp: string }

const isRun = (k: string) => k === 'tool_use' || k === 'tool_result' || k === 'thinking';
const make = (kind: ChatRowModel['kind'], items: ChatItem[]): ChatRowModel => ({
  key: items[0].id,
  kind,
  items,
  // Changes only when the row's content does, so memoised rows skip re-rendering.
  stamp: `${items.length}:${items[items.length - 1].id}:${items.reduce((n, i) => n + (i.html?.length ?? 0) + (i.text?.length ?? 0), 0)}`,
});

/** Fold the flat transcript into display rows (port of ChatRowModel.Build). */
export function buildRows(items: ChatItem[]): ChatRowModel[] {
  const rows: ChatRowModel[] = [];
  let run: ChatItem[] = [];
  const flush = () => { if (run.length) rows.push(make('tools', run)); run = []; };
  // Answered questions are rows of their own; their results (maybe from a later update) go with them.
  const answers = new Map<ChatItem, ChatItem>();
  items.forEach((i, n) => {
    if (i.kind !== 'tool_use' || !i.questions?.length) return;
    const r = i.toolUseId ? items.find((x) => x.kind === 'tool_result' && x.toolUseId === i.toolUseId)
      : items[n + 1]?.kind === 'tool_result' ? items[n + 1] : undefined;
    if (r) answers.set(i, r);
  });
  const paired = new Set(answers.values());
  for (let n = 0; n < items.length; n++) {
    const i = items[n];
    if (paired.has(i)) continue;
    if (i.kind === 'tool_use' && i.questions?.length) {
      flush();
      const r = answers.get(i);
      rows.push(make('ask', r ? [i, r] : [i]));
      continue;
    }
    if (isRun(i.kind)) { run.push(i); continue; }
    flush();
    if (i.kind === 'command') {
      const next = items[n + 1];
      rows.push(make('block', next && next.kind === 'output' ? [i, items[++n]] : [i]));
      continue;
    }
    if (i.kind === 'output') { rows.push(make('block', [i])); continue; }
    if (!i.text && !i.html) continue;
    rows.push(make(i.role === 'user' || i.kind === 'user' ? 'user' : 'text', [i]));
  }
  flush();
  return rows;
}

/** The answer to each question in an ask tool's result (undefined: not answered); null when the format is unknown. */
export function askAnswers(questions: string[], result: string): (string | undefined)[] | null {
  // agy: "A1: text", a multi select's answers maybe on the following lines.
  if (/^A\d+:/m.test(result)) {
    const found: (string | undefined)[] = questions.map(() => undefined);
    for (const part of result.split(/^(?=[AQ]\d+:)/m)) {
      const m = /^A(\d+):([\s\S]*)$/.exec(part);
      const a = m?.[2].split('\n').map((l) => l.trim()).filter(Boolean).join(', ').replace(/^\(recommended\)\s*/i, '');
      if (m && a && a !== 'User Skipped') found[Number(m[1]) - 1] = a;
    }
    return found.slice(0, questions.length);
  }
  // claude, opencode: ... "Question"="Answer", "Question"="Answer". ...
  const found = questions.map((q) => {
    const at = result.indexOf(`"${q}"="`);
    if (at < 0) return undefined;
    const rest = result.slice(at + q.length + 4);
    const end = rest.search(/"(?=, "|\.|\s|$)/);
    return (end < 0 ? rest : rest.slice(0, end)) || undefined;
  });
  return found.some((a) => a !== undefined) ? found : null;
}

/** Add or replace rows by id, keeping arrival order. New ids append. */
export function mergeItems(cur: ChatItem[], incoming: ChatItem[]): ChatItem[] {
  if (!incoming.length) return cur;
  const at = new Map(cur.map((r, i) => [r.id, i] as const));
  const next = cur.slice();
  for (const r of incoming) {
    const i = at.get(r.id);
    if (i === undefined) { at.set(r.id, next.length); next.push(r); } else next[i] = r;
  }
  return next;
}

export interface ToolCall { key: string; kind: 'tool' | 'thinking'; use?: ChatItem; result?: ChatItem }

/** Pair each tool_use with the result that follows it; thinking stands alone. */
export function pairCalls(items: ChatItem[]): ToolCall[] {
  const list: ToolCall[] = [];
  for (const i of items) {
    if (i.kind === 'tool_result') {
      let open = i.toolUseId ? list.findLastIndex((c) => c.kind === 'tool' && c.use?.toolUseId === i.toolUseId && !c.result) : -1;
      if (open < 0) open = list.findLastIndex((c) => c.kind === 'tool' && c.use && !c.result);
      if (open >= 0) list[open] = { ...list[open], result: i };
      else list.push({ key: i.id, kind: 'tool', result: i });
    } else if (i.kind === 'thinking') list.push({ key: i.id, kind: 'thinking', use: i });
    else list.push({ key: i.id, kind: 'tool', use: i });
  }
  return list;
}

export function verb(tool: string): [string, string] {
  switch (tool) {
    case 'Read': case 'NotebookRead': return ['Read', 'file'];
    case 'Edit': case 'MultiEdit': case 'str_replace': case 'NotebookEdit': return ['Edited', 'file'];
    case 'Write': return ['Wrote', 'file'];
    case 'Bash': case 'BashOutput': case 'shell': case 'exec': return ['Ran', 'command'];
    case 'Grep': case 'Glob': case 'search': return ['Searched', 'pattern'];
    case 'WebSearch': return ['Searched the web', 'query'];
    case 'WebFetch': return ['Fetched', 'page'];
    case 'Task': case 'Agent': return ['Ran', 'agent'];
    case 'TodoWrite': return ['Updated', 'todo list'];
    default: return [tool, 'call'];
  }
}

const OP_VERB: Record<string, [string, string]> = {
  run: ['Ran', 'command'], read: ['Read', 'file'], edit: ['Edited', 'file'], write: ['Wrote', 'file'], search: ['Searched', 'pattern'],
  fetch: ['Fetched', 'page'], todo: ['Updated todos', 'call'], agent: ['Ran', 'agent'],
};
const callName = (c: ToolCall) => c.use?.tool ?? c.result?.tool ?? 'Tool';

/** The verb and noun of a tool call: from the hub's op when the row has one, else from the tool's name (older hubs). */
export function callVerb(c: ToolCall): [string, string] {
  const op = c.use?.op;
  if (op && op !== 'other' && OP_VERB[op]) return OP_VERB[op];
  if (op === 'other') return [c.use?.label || callName(c), 'call'];
  return verb(callName(c));
}

export function opIcon(op?: string): string {
  switch (op) {
    case 'run': return '$';
    case 'read': return '◉';
    case 'edit': case 'write': return '✎';
    case 'search': return '⌕';
    case 'fetch': return '↗';
    case 'todo': return '☰';
    case 'agent': return '◆';
    default: return '•';
  }
}

function formatGroups(groups: Map<string, { v: string; n: string; count: number }>, thinking: number): string {
  const parts = [...groups.values()].map(({ v, n, count }) => {
    if (v === n || n === 'call') return count === 1 ? v : `${v} ×${count}`;
    const plural = n.endsWith('y') ? n.slice(0, -1) + 'ies' : n + 's';
    return `${v} ${count} ${count === 1 ? n : plural}`;
  });
  if (thinking > 0) parts.push('thought');
  return parts.join(' · ');
}

/** "Edited 3 files · Ran 11 commands · Updated todos · thought" for a run of calls, built from each call's op. */
export function groupPhrase(calls: ToolCall[]): string {
  const groups = new Map<string, { v: string; n: string; count: number }>();
  const files = new Map<string, Set<string>>();
  let thinking = 0;
  for (const c of calls) {
    if (c.kind === 'thinking') { thinking++; continue; }
    const [v, n] = callVerb(c);
    const k = v + '|' + n;
    const g = groups.get(k) ?? { v, n, count: 0 };
    groups.set(k, g);
    const d = c.use?.diff;
    if (d?.files.length) { const s = files.get(k) ?? new Set(); d.files.forEach((f) => s.add(f.path)); files.set(k, s); g.count = s.size; } else g.count++;
  }
  return formatGroups(groups, thinking);
}

/** Total +added / -removed of the diffs in a run of calls. */
export function diffTotals(calls: ToolCall[]): { added: number; removed: number } {
  let added = 0, removed = 0;
  for (const c of calls) for (const f of c.use?.diff?.files ?? []) { added += f.added; removed += f.removed; }
  return { added, removed };
}

/** A path relative to the pane's folder when it is under it. */
export function relPath(p: string, cwd?: string): string {
  if (cwd && p.startsWith(cwd.replace(/\/$/, '') + '/')) return p.slice(cwd.replace(/\/$/, '').length + 1);
  return p;
}

export function toolIcon(tool: string): string {
  switch (verb(tool)[0]) {
    case 'Ran': return tool === 'Task' || tool === 'Agent' ? '◆' : '$';
    case 'Read': return '◉';
    case 'Edited': case 'Wrote': return '✎';
    case 'Searched': case 'Searched the web': return '⌕';
    case 'Fetched': return '↗';
    case 'Updated': return '☰';
    default: return '•';
  }
}

/** "Read 3 files · Ran 2 commands · thought" */
export function phrase(tools: string[], thinking: number): string {
  const groups = new Map<string, { v: string; n: string; count: number }>();
  for (const t of tools) {
    const [v, n] = verb(t);
    const k = v + '|' + n;
    const g = groups.get(k) ?? { v, n, count: 0 };
    g.count++;
    groups.set(k, g);
  }
  const parts = [...groups.values()].map(({ v, n, count }) => {
    if (v === n || n === 'call') return count === 1 ? v : `${v} ×${count}`;
    const plural = n.endsWith('y') ? n.slice(0, -1) + 'ies' : n + 's';
    return `${v} ${count} ${count === 1 ? n : plural}`;
  });
  if (thinking > 0) parts.push('thought');
  return parts.join(' · ');
}
