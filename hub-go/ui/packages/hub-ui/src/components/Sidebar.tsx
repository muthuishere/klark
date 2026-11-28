import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyEvent, type MouseEvent, type ReactNode } from 'react';
import { agentIcon, agentKey, buildHierarchy, displayName, groupRows, hasHierarchy, highlight, paneAgent, paneCwd, paneStatus, parseRecent, serializeRecent, touchRecent, workspaceLabel, type Group, type Row, type WsNode } from '../panes';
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
  /** Where folded groups (`folded`) and the show-all toggle (`showall`) are remembered. Default localStorage. */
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
}

const plainClick = (e: MouseEvent) => e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;

const GitBadge = ({ ahead, behind }: { ahead?: number; behind?: number }) => (
  ahead || behind ? <span className="gitb" title={`${ahead ?? 0} ahead, ${behind ?? 0} behind`}>{ahead ? <span className="up">↑{ahead}</span> : null}{behind ? <span className="down">↓{behind}</span> : null}</span> : null
);

const Hl = ({ text, words }: { text: string; words: string[] }) => (
  words.length === 0 ? <>{text}</> : <>{highlight(text, words).map((p, i) => (p.hit ? <mark key={i}>{p.text}</mark> : <span key={i}>{p.text}</span>))}</>
);

/** Agents as a tree: project folder, then its agents with tree lines. Search (⌘K) ranks best match first and keeps the tree; with no search, the most recently touched first. Enter opens the top match, Esc clears. */
export function Sidebar({ items, loaded = true, current, hrefFor, onOpen, filter: filterProp, onFilterChange, store = defaultStorage, renderGroupExtra, renderSubtitle, header, belowHeader, footer, empty }: SidebarProps) {
  const [own, setOwn] = useState('');
  const filter = filterProp ?? own;
  const setFilter = (f: string) => { if (filterProp === undefined) setOwn(f); onFilterChange?.(f); };
  const [showAll, setShowAll] = useState(() => store.get('showall') === '1');
  const [folded, setFolded] = useState<Set<string>>(() => new Set((store.get('folded') ?? '').split('\n').filter(Boolean)));
  const [recent, setRecent] = useState<Record<string, number>>(() => parseRecent(store.get('recent')));
  const search = useRef<HTMLInputElement>(null);
  const touch = (m: string, p: string) => setRecent((prev) => { const n = touchRecent(prev, m, p); store.set('recent', serializeRecent(n)); return n; });
  // An agent opened by link (or elsewhere) counts as touched too.
  useEffect(() => { if (current) touch(current.machine, current.pane); /* eslint-disable-next-line react-hooks/exhaustive-deps */ }, [current?.machine, current?.pane]);

  useEffect(() => {
    const k = (e: KeyboardEvent) => { if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); search.current?.focus(); } };
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, []);

  // Machines that send the hierarchy fields get the machine > session > workspace > worktree tree; the rest keep the folder grouping.
  const plain = useMemo(() => items.filter((i) => !hasHierarchy(i.tree)), [items]);
  const rows: Row[] = useMemo(() => plain.filter((i) => i.machine.online).flatMap(({ machine, tree }) =>
    (tree?.panes ?? []).map((pane) => ({ machineId: machine.id, machineName: machine.name, pane, session: workspaceLabel(tree, pane.workspace_id) }))), [plain]);
  const hier = useMemo(() => buildHierarchy(items, filter, showAll, recent), [items, filter, showAll, recent]);
  const groups = useMemo(() => groupRows(rows, filter, showAll, recent), [rows, filter, showAll, recent]);
  const words = useMemo(() => filter.split(/\s+/).filter(Boolean), [filter]);
  const offline = items.filter((i) => !i.machine.online);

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
    const top = hier.flat[0] ?? groups[0]?.rows[0];
    if (e.key !== 'Enter' || !top) return;
    e.preventDefault();
    touch(top.machineId, top.pane.pane_id);
    if (onOpen) onOpen(top.machineId, top.pane.pane_id, e as unknown as MouseEvent);
    else { const h = hrefFor?.(top.machineId, top.pane.pane_id); if (h) window.location.assign(h); }
  };

  // `ws` set = the hierarchy's one-line form: no second line, the agent kind only as icon and tooltip; a workspace with a single agent shows its name as a muted prefix.
  const entry = (r: Row, tl: string, depth: number, ws?: WsNode, pre = '') => {
    const st = paneStatus(r.pane);
    const agent = paneAgent(r.pane);
    const cur = current?.machine === r.machineId && current?.pane === r.pane.pane_id;
    const tip = ws ? [pre, pre ? ws.branch : '', agent?.toLowerCase(), st === 'blocked' ? 'needs you' : '', paneCwd(r.pane)].filter(Boolean).join(' · ') : paneCwd(r.pane);
    return (
      <a key={r.machineId + '/' + r.pane.pane_id} href={hrefFor?.(r.machineId, r.pane.pane_id)} className={'ent' + (ws ? ' c' : '') + (cur ? ' cur' : '')} title={tip}
        style={depth ? { marginLeft: depth * 12 } : undefined} onClick={click(r.machineId, r.pane.pane_id)} aria-current={cur ? 'page' : undefined}>
        <span className={'dot dot-' + (st || 'none')} aria-hidden="true" />
        <span className="badge-a" data-agent={agentKey(agent)} aria-hidden="true">{agentIcon(agent)}</span>
        <span className="ent-title">
          {tl && <span className="tl" aria-hidden="true">{tl}</span>}
          {ws && pre && <span className="ws-pre"><Hl text={pre} words={words} /></span>}
          <Hl text={displayName(r.pane)} words={words} />
        </span>
        {ws && pre ? <GitBadge ahead={ws.ahead} behind={ws.behind} /> : <span className="ent-time">{st === 'blocked' ? '!' : ''}</span>}
        {!ws && (
          <span className="ent-sub">
            {st === 'blocked' && <b className="needs">needs you · </b>}
            {renderSubtitle ? renderSubtitle(r) : <>
              {agent && <><b className="kind">{agent.toLowerCase()}</b> · </>}
              {r.machineName} · {r.session}
            </>}
          </span>
        )}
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
        <button type="button" className={'proj-head ws-head' + (w.linked ? ' linked' : '')} style={{ paddingLeft: 8 + depth * 12 }} aria-expanded={open} onClick={() => fold(k)} title={[...ctx, w.label, w.branch].filter(Boolean).join(' · ')}>
          {linked && <span className="tl" aria-hidden="true">└─</span>}<span className="chev">{open ? '▾' : '▸'}</span>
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
        <kbd>⌘K</kbd>
      </div>
      <nav className="side-list" aria-label="Panes">
        {loaded && items.length === 0 && (empty ?? <p className="empty pad">No machines are linked yet.</p>)}
        {hier.machines.map((m) => {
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
                const ctx = [...(showMachines && chain ? [m.name] : []), ...(!sHead && sessionCount > 1 ? [s.name] : [])];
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
        {groups.map((g) => {
          const open = !folded.has(g.key);
          return (
            <section className="proj" key={g.key}>
              <button type="button" className="proj-head" title={g.path} aria-expanded={open} onClick={() => fold(g.key)}>
                <span className="chev">{open ? '▾' : '▸'}</span><span className="proj-name"><Hl text={g.name} words={words} /></span><span className="proj-n">{g.rows.length}</span>
                {renderGroupExtra?.(g)}
              </button>
              {open && g.rows.map((r, ri) => entry(r, ri === g.rows.length - 1 ? '└─' : '├─', 0))}
            </section>
          );
        })}
        {filter && groups.length === 0 && hier.machines.length === 0 && <p className="empty pad">No match.</p>}
        {offline.length > 0 && !filter && (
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
