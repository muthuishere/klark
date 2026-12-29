import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyEvent, type ReactNode } from 'react';
import { matchPath, useLocation, useNavigate } from 'react-router-dom';
import { agentIcon, agentKey, displayName, folderName, highlight, paneAgent, paneCwd, paneStatus, type Row } from '@muthuishere/klark-hub-ui';
import { allAgents, nextBlocked, rankAgents } from '../lib/agents';
import { HELP_EVENT, isMac, keyLabel, LOCAL_KEYS, matchShortcut, setSingleKeys, SHORTCUTS, singleKeysOn } from '../lib/shortcuts';
import { useMachines } from '../shell';
import { paneHref } from './AppSidebar';

const SHOWN = 50;

/** The hub's keys (lib/shortcuts), the jump-to-agent box and the list of keys. */
export function Shortcuts() {
  const { items } = useMachines();
  const nav = useNavigate();
  const loc = useLocation();
  const [open, setOpen] = useState<'palette' | 'help' | null>(null);
  const [notice, setNotice] = useState('');
  const back = useRef<HTMLElement | null>(null);

  const show = (what: 'palette' | 'help') => {
    if (!open) back.current = document.activeElement as HTMLElement | null;
    setOpen(what);
  };
  const close = (restore = true) => {
    setOpen(null);
    if (restore && back.current?.isConnected) back.current.focus();
  };
  const go = (machine: string, pane: string) => {
    document.documentElement.classList.remove('drawer-open');
    nav(paneHref(machine, pane));
  };
  const here = matchPath('/m/:machine/p/:pane', loc.pathname)?.params;
  const current = here?.machine && here.pane ? { machine: here.machine, pane: here.pane } : undefined;

  const handle = useRef<(e: KeyboardEvent) => void>(() => {});
  handle.current = (e) => {
    const id = matchShortcut(e, { singleKeys: singleKeysOn() });
    if (!id) return;
    if (open) { // a dialog is up: only its own two keys and Escape reach past it
      if (id === 'escape') close();
      else if (id === 'palette') { if (open === 'palette') close(); else show('palette'); }
      else return;
      e.preventDefault();
      return;
    }
    const composer = document.querySelector<HTMLTextAreaElement>('.composer textarea');
    if (id === 'escape') {
      const at = document.activeElement;
      if (at && at === composer) composer.blur();
      else if (document.documentElement.classList.contains('drawer-open')) document.documentElement.classList.remove('drawer-open');
      else return;
    } else if (id === 'palette') show('palette');
    else if (id === 'help') show('help');
    else if (id === 'next' || id === 'prev') {
      // The sidebar's own rows, so the order is the one on screen (search, Recent tab and folded groups included).
      const rows = [...document.querySelectorAll<HTMLAnchorElement>('.side-list a.ent[data-pane]')];
      if (!rows.length) return;
      const at = rows.findIndex((a) => a.dataset.machine === current?.machine && a.dataset.pane === current?.pane);
      const d = id === 'next' ? 1 : -1;
      const to = rows[at < 0 ? (d > 0 ? 0 : rows.length - 1) : (at + d + rows.length) % rows.length];
      to.scrollIntoView?.({ block: 'nearest' });
      to.click();
    } else if (id === 'needs') {
      const r = nextBlocked(allAgents(items), current);
      if (r) go(r.machineId, r.pane.pane_id); else setNotice('No other agent needs you.');
    } else if (id === 'message') {
      if (!composer) return;
      composer.focus();
    } else if (id === 'view') {
      if (!current) return;
      const q = new URLSearchParams(loc.search);
      if (q.get('view') === 'terminal') q.delete('view'); else q.set('view', 'terminal');
      nav({ pathname: loc.pathname, search: q.toString() }, { replace: true });
    }
    e.preventDefault();
  };
  useEffect(() => {
    const k = (e: KeyboardEvent) => handle.current(e);
    const help = () => { back.current = null; setOpen('help'); };
    window.addEventListener('keydown', k);
    window.addEventListener(HELP_EVENT, help);
    return () => { window.removeEventListener('keydown', k); window.removeEventListener(HELP_EVENT, help); };
  }, []);
  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => setNotice(''), 2500);
    return () => clearTimeout(t);
  }, [notice]);

  return (
    <>
      {open === 'palette' && <Palette rows={allAgents(items)} onClose={() => close()} onPick={(r) => { close(false); go(r.machineId, r.pane.pane_id); }} />}
      {open === 'help' && <Help onClose={() => close()} />}
      <div className="key-notice" role="status" aria-live="polite">{notice}</div>
    </>
  );
}

function Dialog({ label, onClose, children }: { label: string; onClose: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  // Tab stays inside: the page behind is not reachable while this is up.
  const trap = (e: ReactKeyEvent) => {
    if (e.key !== 'Tab') return;
    const all = [...box.current!.querySelectorAll<HTMLElement>('input, button')];
    if (!all.length) return;
    e.preventDefault();
    const at = all.indexOf(document.activeElement as HTMLElement);
    all[(at + (e.shiftKey ? -1 : 1) + all.length) % all.length].focus();
  };
  return (
    <div className="kbar" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="kbar-box" role="dialog" aria-modal="true" aria-label={label} ref={box} onKeyDown={trap}>{children}</div>
    </div>
  );
}

const Marked = ({ text, words }: { text: string; words: string[] }) => <>{words.length ? highlight(text, words).map((p, i) => (p.hit ? <mark key={i}>{p.text}</mark> : p.text)) : text}</>;

function Palette({ rows, onPick, onClose }: { rows: Row[]; onPick: (r: Row) => void; onClose: () => void }) {
  const [q, setQ] = useState('');
  const [sel, setSel] = useState(0);
  const found = rankAgents(rows, q).slice(0, SHOWN);
  const at = Math.min(sel, found.length - 1);
  const words = q.split(/\s+/).filter(Boolean);
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => { list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' }); }, [at, q]);
  const key = (e: ReactKeyEvent) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (found.length) setSel((at + (e.key === 'ArrowDown' ? 1 : -1) + found.length) % found.length);
    } else if (e.key === 'Enter' && !e.nativeEvent.isComposing && found[at]) { e.preventDefault(); onPick(found[at]); }
  };
  return (
    <Dialog label="Jump to an agent" onClose={onClose}>
      <input autoFocus type="text" role="combobox" aria-expanded="true" aria-controls="kbar-list" aria-activedescendant={at >= 0 ? 'kbar-' + at : undefined}
        aria-label="Jump to an agent" placeholder="Name, machine or folder" autoComplete="off" spellCheck={false} value={q}
        onChange={(e) => { setQ(e.target.value); setSel(0); }} onKeyDown={key} />
      <ul id="kbar-list" role="listbox" aria-label="Agents" ref={list}>
        {found.map((r, i) => {
          const st = paneStatus(r.pane);
          return (
            <li key={r.machineId + '/' + r.pane.pane_id} id={'kbar-' + i} role="option" aria-selected={i === at}
              onMouseMove={() => setSel(i)} onMouseDown={(e) => { e.preventDefault(); onPick(r); }}>
              <span className={'dot dot-' + (st || 'none')} aria-hidden="true" />
              <span className="badge-a" data-agent={agentKey(paneAgent(r.pane))} aria-hidden="true">{agentIcon(paneAgent(r.pane))}</span>
              <span className="kbar-name"><Marked text={displayName(r.pane)} words={words} /></span>
              <span className="kbar-where"><Marked text={[folderName(paneCwd(r.pane)), r.machineName].join(' · ')} words={words} /></span>
              {st === 'blocked' && <span className="kbar-needs">needs you</span>}
            </li>
          );
        })}
      </ul>
      {found.length === 0 && <p className="empty pad" role="status">No agent matches.</p>}
    </Dialog>
  );
}

function Help({ onClose }: { onClose: () => void }) {
  const [single, setSingle] = useState(singleKeysOn);
  const mac = isMac();
  const row = (label: string, keys: string[]) => (
    <tr key={label}><th scope="row">{label}</th><td>{keys.map((k) => <kbd key={k}>{keyLabel(k, mac)}</kbd>)}</td></tr>
  );
  return (
    <Dialog label="Keyboard shortcuts" onClose={onClose}>
      <div className="kbar-head"><h2>Keyboard shortcuts</h2><button type="button" className="icon" aria-label="Close" autoFocus onClick={onClose}>×</button></div>
      <div className="kbar-keys">
        <table><tbody>{SHORTCUTS.map((s) => row(s.label, s.keys))}</tbody></table>
        <h3>In a text box</h3>
        <table><tbody>{LOCAL_KEYS.map((s) => row(s.label, s.keys))}</tbody></table>
        <p className="muted">The live terminal keeps its keys.</p>
        <label className="toggle"><input type="checkbox" checked={single} onChange={(e) => { setSingle(e.target.checked); setSingleKeys(e.target.checked); }} /> Single-key shortcuts</label>
      </div>
    </Dialog>
  );
}
