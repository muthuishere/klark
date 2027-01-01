import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyEvent, type MouseEvent, type ReactNode } from 'react';
import { AGENT_KINDS, agentIcon, agentKey, agentKind, parseKinds, buildHierarchy, displayName, folderName, groupRows, hasHierarchy, highlight, machineNote, paneAgent, paneCwd, paneStatus, parseRecent, recentKey, rowScore, serializeRecent, touchRecent, workspaceLabel, type AgentKind, type Group, type Row, type WsNode } from '../panes';
import { defaultStorage, type Storage } from '../storage';
import type { MachineTree } from '../types';

export interface SidebarProps {
  /** Machines and their trees (Transport.machines + tree). Offline machines are listed apart. */
  items: MachineTree[];
  loaded?: boolean;
  /** The open agent, marked current. */
  current?: { machine: string; pane: string };
  /** The link of an agent (or of a machine, when pane is undefined); used as the anchor's href. */
  hrefFor?: (machine: string, pane?: string) => string;
  /** A plain left click on an entry (the default navigation is prevented when given). */
  onOpen?: (machine: string, pane: string | undefined, e: MouseEvent) => void;
  /** Controlled search text; omit to keep it inside. */
  filter?: string;
  onFilterChange?: (f: string) => void;
  /** Where folded groups (`folded`), the show-all toggle (`showall`) and the picked agent kinds (`kinds`) are remembered. Default localStorage. */
  store?: Storage;
  /** Extra content in a group's header (after its count). */
  renderGroupExtra?: (g: Group) => ReactNode;
  /** A row's second line. Default: "needs you · kind · machine · session". The "needs you" mark stays in front either way. */
  renderSubtitle?: (r: Row) => ReactNode;
  header?: ReactNode;
  /** Blocks under the header (lists, alerts), stacked full width: never in the header's one row. */
  belowHeader?: ReactNode;
  /** Right side of the footer (account menu, theme...). */
  footer?: ReactNode;
  /** Shown when there are no machines. */
  empty?: ReactNode;
  /** On top of the list, e.g. that the hub does not answer. Replaces the "Loading agents…" line. */
  notice?: ReactNode;
  /** Cmd/Ctrl+K focuses the search box. false: the host owns that key. Default true. */
  searchKey?: boolean;
}

const RECENT_SHOWN = 20;
const plainClick = (e: MouseEvent) => e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;

const GitBadge = ({ ahead, behind }: { ahead?: number; behind?: number }) => (
  ahead || behind ? <span className="gitb" title={`${ahead ?? 0} ahead, ${behind ?? 0} behind`}>{ahead ? <span className="up">↑{ahead}</span> : null}{behind ? <span className="down">↓{behind}</span> : null}</span> : null
);

const Hl = ({ text, words }: { text: string; words: string[] }) => (
  words.length === 0 ? <>{text}</> : <>{highlight(text, words).map((p, i) => (p.hit ? <mark key={i}>{p.text}</mark> : <span key={i}>{p.text}</span>))}</>
);

/** Agents as a tree: project folder, then its agents with tree lines. Search (⌘K) ranks best match first and keeps the tree; with no search, the machine's own order (clicking never reorders); a small collapsible Recent section on top lists the last opened agents. Enter opens the top match, Esc clears. With two or more kinds of agent running, chips under the tabs filter both tabs by kind. */
export function Sidebar({ items, loaded = true, current, hrefFor, onOpen, filter: filterProp, onFilterChange, store = defaultStorage, renderGroupExtra, renderSubtitle, header, belowHeader, footer, empty, notice, searchKey = true }: SidebarProps) {
  const [own, setOwn] = useState('');
  const filter = filterProp ?? own;
  const setFilter = (f: string) => { if (filterProp === undefined) setOwn(f); onFilterChange?.(f); };
  const [showAll, setShowAll] = useState(() => store.get('showall') === '1');
  const [folded, setFolded] = useState<Set<string>>(() => new Set((store.get('folded') ?? '').split('\n').filter(Boolean)));
  const [recent, setRecent] = useState<Record<string, number>>(() => parseRecent(store.get('recent')));
  const [tab, setTabState] = useState<'all' | 'recent'>(() => (store.get('tab') === 'recent' ? 'recent' : 'all'));
  const [picked, setPicked] = useState<Set<AgentKind>>(() => parseKinds(store.get('kinds')));
  const pick = (n: Set<AgentKind>) => { setPicked(n); store.set('kinds', [...n].join('\n') || null); };
  // A chip tap starts from the stored pick, not the applied one: a hidden 'shell' pick stays.
  const togglePick = (k: AgentKind) => { const n = new Set(picked); if (!n.delete(k)) n.add(k); pick(n); };
  // The Recent list is a snapshot taken when the sidebar mounts or the tab is opened: clicking records to storage but never re-sorts what is on screen.
  const snap = () => Object.entries(parseRecent(store.get('recent'))).sort((a, b) => b[1] - a[1]).map(([k]) => k);
  const [snapshot, setSnapshot] = useState<string[]>(snap);
  const setTab = (t: 'all' | 'recent') => { if (t === tab) return; if (t === 'recent') setSnapshot(snap()); setTabState(t); store.set('tab', t === 'recent' ? 'recent' : null); };
  const listRef = useRef<HTMLElement>(null);
  const saveTimer = useRef<ReturnType<typeof setTimeout>>();
  const firstShow = useRef(true);
  const search = useRef<HTMLInputElement>(null);
  const touch = (m: string, p: string) => setRecent((prev) => { const n = touchRecent(prev, m, p); store.set('recent', serializeRecent(n)); return n; });
  // An agent opened by link (or elsewhere) counts as touched too.
  useEffect(() => { if (current) touch(current.machine, current.pane); /* eslint-disable-next-line react-hooks/exhaustive-deps */ }, [current?.machine, current?.pane]);

  useEffect(() => {
    if (!searchKey) return;
    const k = (e: KeyboardEvent) => { if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); search.current?.focus(); } };
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, [searchKey]);

  // Machines that send the hierarchy fields get the machine > session > workspace > worktree tree; the rest keep the folder grouping.
  const plain = useMemo(() => items.filter((i) => !hasHierarchy(i.tree)), [items]);
  const rows: Row[] = useMemo(() => plain.filter((i) => i.machine.online).flatMap(({ machine, tree }) =>
    (tree?.panes ?? []).map((pane) => ({ machineId: machine.id, machineName: machine.name, pane, session: workspaceLabel(tree, pane.workspace_id) }))), [plain]);
  // The applied pick: shells are not listed without "Show all panes", so a 'shell' pick waits until then.
  const kinds = useMemo(() => new Set([...picked].filter((k) => showAll || k !== 'shell')), [picked, showAll]);
  const hier = useMemo(() => buildHierarchy(items, filter, showAll, kinds), [items, filter, showAll, kinds]);
  const groups = useMemo(() => groupRows(rows, filter, showAll, kinds), [rows, filter, showAll, kinds]);
  // Chip counts come from the same rows as the list, before search and the pick.
  const chips = useMemo(() => {
    const all = [...buildHierarchy(items, '', showAll).flat, ...groupRows(rows, '', showAll).flatMap((g) => g.rows)];
    const n = new Map<AgentKind, number>();
    const needs = new Set<AgentKind>();
    for (const r of all) {
      const k = agentKind(r.pane);
      n.set(k, (n.get(k) ?? 0) + 1);
      if (paneStatus(r.pane) === 'blocked') needs.add(k);
    }
    if (!items.length || (n.size < 2 && !kinds.size)) return [];
    return AGENT_KINDS.filter((k) => n.has(k.kind) || kinds.has(k.kind)).map((k) => ({ ...k, n: n.get(k.kind) ?? 0, need: needs.has(k.kind) }));
  }, [items, rows, showAll, kinds]);
  const words = useMemo(() => filter.split(/\s+/).filter(Boolean), [filter]);
  const recentRows = useMemo(() => {
    const byKey = new Map<string, Row>();
    for (const r of [...hier.flat, ...groups.flatMap((g) => g.rows)]) byKey.set(recentKey(r.machineId, r.pane.pane_id), r);
    const hit = (r: Row) => words.length === 0 || rowScore(r, words) > 0; // search narrows the tab, the order stays
    return snapshot.flatMap((k) => byKey.get(k) ?? []).filter(hit).slice(0, RECENT_SHOWN);
  }, [hier, groups, snapshot, words]);
  const hasItems = items.length > 0;
  // Restore the saved scroll once the list has content; then bring the open agent into view only if it is off-screen (no jump when visible).
  useLayoutEffect(() => {
    const el = listRef.current;
    if (!el || !hasItems) return;
    const saved = Number(store.get('scroll:' + tab));
    if (saved > 0) el.scrollTop = saved;
    if (firstShow.current) {
      firstShow.current = false;
      const cur = el.querySelector<HTMLElement>('.ent.cur');
      if (cur && cur.scrollIntoView) {
        const a = cur.getBoundingClientRect(), b = el.getBoundingClientRect();
        if (b.height > 0 && (a.top < b.top || a.bottom > b.bottom)) cur.scrollIntoView({ block: 'nearest' });
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, hasItems]);
  const onScroll = () => {
    clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(() => { if (listRef.current) store.set('scroll:' + tab, String(Math.round(listRef.current.scrollTop))); }, 150);
  };
  const offline = items.filter((i) => !i.machine.online);
  // Why a list narrowed by search or the pick is empty. Not while there are no machines: that has its own line and no chips to clear.
  const narrowed = kinds.size > 0 && hasItems;
  // A machine whose agents are not here yet has its own note: don't claim that none are running.
  const waiting = items.some((i) => i.machine.online && !i.tree);
  const named = AGENT_KINDS.filter((k) => k.kind !== 'shell' && kinds.has(k.kind)).map((k) => (k.kind === 'other' ? 'other' : k.label)).join(' or ');
  const pickedText = [named && `${named} agents`, kinds.has('shell') && 'shells'].filter(Boolean).join(' or ');
  // An online machine that adds no row says why: the list is never silently empty.
  const notes = items.filter((i) => i.machine.online).flatMap((i) => {
    const text = machineNote(i, showAll);
    return text ? [{ id: i.machine.id, text }] : [];
  });

  const fold = (k: string) => {
    const n = new Set(folded);
    if (!n.delete(k)) n.add(k);
    setFolded(n);
    store.set('folded', [...n].join('\n'));
  };
  const click = (m: string, p?: string) => (e: MouseEvent) => {
    if (p) touch(m, p);
    if (!onOpen || !plainClick(e)) return;
    e.preventDefault();
    onOpen(m, p, e);
  };
  const onSearchKey = (e: ReactKeyEvent<HTMLInputElement>) => {
    if (e.key === 'Escape' && filter) { e.preventDefault(); setFilter(''); return; }
    const top = tab === 'recent' ? recentRows[0] : hier.flat[0] ?? groups[0]?.rows[0];
    if (e.key !== 'Enter' || !top) return;
    e.preventDefault();
    touch(top.machineId, top.pane.pane_id);
    if (onOpen) onOpen(top.machineId, top.pane.pane_id, e as unknown as MouseEvent);
    else { const h = hrefFor?.(top.machineId, top.pane.pane_id); if (h) window.location.assign(h); }
  };

  // `ws` set = the hierarchy's one-line form: no second line, the agent kind only as icon and tooltip; a workspace with a single agent shows its name as a muted prefix.
  const entry = (r: Row, tl: string, depth: number, ws?: WsNode, pre = '', recentRow = false) => {
    const st = paneStatus(r.pane);
    const agent = paneAgent(r.pane);
    const cur = current?.machine === r.machineId && current?.pane === r.pane.pane_id;
    // A Recent row is one compact line too, with the muted ancestor path in front.
    if (recentRow) pre = [items.filter((i) => i.machine.online).length > 1 ? r.machineName : '', r.session, r.workspace].filter((x, i, a) => x && a.indexOf(x) === i).join(' · ');
    const compact = !!ws || recentRow || ws === undefined && !!pre;
    const nMachines = items.filter((i) => i.machine.online).length;
    const title = displayName(r.pane);
    // Legacy second line: only what neither the group header (folder) nor the title already says.
    const subParts = ws || recentRow ? [] : [
      agent && !title.toLowerCase().includes(agent.toLowerCase()) ? agent.toLowerCase() : '',
      nMachines > 1 ? r.machineName : '',
      r.session && r.session !== folderName(paneCwd(r.pane)) && r.session !== title && r.session !== r.machineName ? r.session : '',
    ].filter(Boolean);
    const sub = renderSubtitle ? renderSubtitle(r) : subParts.join(' · ');
    const tip = ws ? [pre, pre ? ws.branch : '', agent?.toLowerCase(), st === 'blocked' ? 'needs you' : '', paneCwd(r.pane)].filter(Boolean).join(' · ') : paneCwd(r.pane);
    return (
      <a key={(recentRow ? 'r:' : '') + r.machineId + '/' + r.pane.pane_id} data-machine={r.machineId} data-pane={r.pane.pane_id} href={hrefFor?.(r.machineId, r.pane.pane_id)} className={'ent' + (compact ? ' c' : '') + (cur ? ' cur' : '') + (depth ? ' nest' : '')} title={tip}
        style={depth ? { marginLeft: depth * 12 } : undefined} onClick={click(r.machineId, r.pane.pane_id)} aria-current={cur ? 'page' : undefined}>
        <span className={'dot dot-' + (st || 'none')} aria-hidden="true" />
        <span className="badge-a" data-agent={agentKey(agent)} aria-hidden="true">{agentIcon(agent)}</span>
        <span className="ent-title">
          {compact && pre && <span className="ws-pre"><Hl text={pre} words={words} /></span>}
          <Hl text={displayName(r.pane)} words={words} />
        </span>
        {st === 'blocked' ? <span className="ent-time needs">needs you</span> : ws && pre ? <GitBadge ahead={ws.ahead} behind={ws.behind} /> : <span className="ent-time" />}
        {!compact && sub && <span className="ent-sub">{sub}</span>}
      </a>
    );
  };
  // A level with exactly one child is flattened into it (recursively): its name travels on as a muted prefix (`ctx`) so context is not lost.
  // A workspace with one agent and no worktrees is ONE row; a main checkout holding only one worktree shows that worktree directly.
  // Otherwise a header (repo or linked worktree) with its agents, and a main checkout lists its worktrees under it. Tree lines only mark a linked worktree.
  const workspace = (w: WsNode, mid: string, depth: number, linked: boolean, ctx: string[]): ReactNode => {
    if (w.rows.length === 0 && w.trees.length === 1) return workspace(w.trees[0], mid, depth, true, [...ctx, w.label]);
    if (w.rows.length === 1 && w.trees.length === 0) return entry(w.rows[0], linked ? '└─' : '', depth, w, [...ctx, w.label].join(' · '));
    const k = `w:${mid}/${w.id}`;
    const open = !folded.has(k);
    return (
      <div className="ws" key={k}>
        <button type="button" className={'proj-head ws-head' + (w.linked ? ' linked' : '') + (depth ? ' nest' : '')} style={{ paddingLeft: 8 + depth * 12 }} aria-expanded={open} onClick={() => fold(k)} title={[...ctx, w.label, w.branch].filter(Boolean).join(' · ')}>
          <span className="chev">{open ? '▾' : '▸'}</span>
          {ctx.length > 0 && <span className="ws-pre">{ctx.join(' · ')}</span>}
          <span className="proj-name"><Hl text={w.label} words={words} /></span>
          {w.branch && w.branch !== w.label && <span className="branch"><Hl text={w.branch} words={words} /></span>}
          <GitBadge ahead={w.ahead} behind={w.behind} /><span className="proj-n">{w.count}</span>
        </button>
        {open && w.rows.map((r) => entry(r, '', depth + 1, w))}
        {open && w.trees.map((t) => workspace(t, mid, depth + 1, true, []))}
      </div>
    );
  };
  // One machine (and no folder-grouped machines) hides the machine level.
  const showMachines = hier.machines.length > 1 || groups.length > 0;
  const sessionCount = hier.machines.reduce((a, m) => a + m.sessions.length, 0);

  return (
    <aside className="side" aria-label="Agents">
      {header && <div className="side-head">{header}</div>}
      {belowHeader && <div className="side-below">{belowHeader}</div>}
      <div className="side-search">
        <input ref={search} type="search" placeholder="Search agents" aria-label="Search agents" value={filter} onChange={(e) => setFilter(e.target.value)} onKeyDown={onSearchKey} />
        {searchKey && <kbd>{/Mac|iP(hone|ad|od)/.test(navigator.platform) ? '⌘K' : 'Ctrl K'}</kbd>}
      </div>
      <div className="side-tabs" role="tablist" aria-label="Agent list">
        {(['all', 'recent'] as const).map((t) => (
          <button key={t} type="button" role="tab" className="side-tab" aria-selected={tab === t} onClick={() => setTab(t)}>{t === 'all' ? 'All' : 'Recent'}</button>
        ))}
      </div>
      {chips.length > 0 && (
        <div className={'kinds' + (kinds.size ? ' on' : '')} role="group" aria-label="Filter by agent">
          {chips.map((c) => (
            <button key={c.kind} type="button" className="kchip" aria-pressed={kinds.has(c.kind)} aria-label={`${c.label}, ${c.n}${c.need ? ', needs you' : ''}`} onClick={() => togglePick(c.kind)}>
              <span className="badge-a" data-agent={c.kind} aria-hidden="true">{c.icon}</span>
              {c.label} <span className="n">{c.n}</span>
              {c.need && <span className="need" title="needs you" />}
            </button>
          ))}
          {kinds.size > 0 && <button type="button" className="kclear" onClick={() => pick(new Set())}>Clear</button>}
        </div>
      )}
      <nav className="side-list" aria-label="Panes" ref={listRef} onScroll={onScroll}>
        {notice}
        {!loaded && items.length === 0 && !notice && <p className="empty pad" role="status">Loading agents…</p>}
        {tab === 'all' && !filter && notes.map((n) => <p key={'n:' + n.id} className="empty pad" role="status">{n.text}</p>)}
        {tab === 'all' && loaded && items.length === 0 && (empty ?? <p className="empty pad">No machines are linked yet.</p>)}
        {tab === 'recent' && (
          <section className="proj recent" aria-label="Recent">
            {recentRows.map((r) => entry(r, '', 0, undefined, '', true))}
            {recentRows.length === 0 && <p className="empty pad">{filter ? 'No match.' : narrowed ? `No recently opened ${pickedText}.` : 'Nothing opened yet.'}</p>}
          </section>
        )}
        {tab === 'all' && hier.machines.map((m) => {
          const mk = `m:${m.id}`;
          // A machine with one session holding one workspace is not a level of its own: it travels on as a prefix.
          const chain = m.sessions.length === 1 && m.sessions[0].workspaces.length === 1;
          const mHead = showMachines && !chain;
          const mopen = !mHead || !folded.has(mk);
          const base = mHead ? 1 : 0;
          return (
            <section className="proj hier" key={mk}>
              {mHead && (
                <button type="button" className="proj-head machine-head" aria-expanded={mopen} onClick={() => fold(mk)}>
                  <span className="chev">{mopen ? '▾' : '▸'}</span><span className="proj-name"><Hl text={m.name} words={words} /></span><span className="proj-n">{m.count}</span>
                </button>
              )}
              {mopen && m.sessions.map((s) => {
                const sk = `s:${s.key}`;
                const sHead = m.sessions.length > 1 && s.workspaces.length > 1;
                const sopen = !sHead || !folded.has(sk);
                const ctx = [...(showMachines && chain ? [m.name] : []), ...(!sHead && sessionCount > 1 && s.name !== 'default' ? [s.name] : [])];
                return (
                  <div className="sess" key={sk}>
                    {sHead && (
                      <button type="button" className="proj-head sess-head" style={{ paddingLeft: 8 + base * 12 }} aria-expanded={sopen} onClick={() => fold(sk)}>
                        <span className="chev">{sopen ? '▾' : '▸'}</span><span className="proj-name"><Hl text={s.name} words={words} /></span><span className="proj-n">{s.count}</span>
                      </button>
                    )}
                    {sopen && s.workspaces.map((w) => workspace(w, m.id, base + (sHead ? 1 : 0), false, ctx))}
                  </div>
                );
              })}
            </section>
          );
        })}
        {tab === 'all' && groups.map((g) => {
          const open = !folded.has(g.key);
          // A folder with one agent is just that row, the folder a muted prefix: no header heavier than the row.
          if (g.rows.length === 1 && !renderGroupExtra) return <section className="proj single" key={g.key}>{entry(g.rows[0], '', 0, undefined, g.name)}</section>;
          return (
            <section className="proj" key={g.key}>
              <button type="button" className="proj-head" title={g.path} aria-expanded={open} onClick={() => fold(g.key)}>
                <span className="chev">{open ? '▾' : '▸'}</span><span className="proj-name"><Hl text={g.name} words={words} /></span><span className="proj-n">{g.rows.length}</span>
                {renderGroupExtra?.(g)}
              </button>
              {open && g.rows.map((r) => entry(r, '', 0))}
            </section>
          );
        })}
        {tab === 'all' && (filter || (narrowed && !waiting)) && groups.length === 0 && hier.machines.length === 0 && <p className="empty pad">{filter ? 'No match.' : `No ${pickedText} are running.`}</p>}
        {tab === 'all' && offline.length > 0 && !filter && !kinds.size && (
          <section className="proj">
            <div className="proj-head static"><span className="proj-name">Offline machines</span></div>
            {offline.map(({ machine }) => (
              <a key={machine.id} href={hrefFor?.(machine.id)} className="ent off" onClick={click(machine.id)}>
                <span className="dot dot-none" /><span className="ent-title">{machine.name || machine.id}</span><span />
              </a>
            ))}
          </section>
        )}
      </nav>
      <div className="side-foot">
        <label className="toggle"><input type="checkbox" checked={showAll} onChange={(e) => { setShowAll(e.target.checked); store.set('showall', e.target.checked ? '1' : null); }} /> Show all panes</label>
        {footer}
      </div>
    </aside>
  );
}
