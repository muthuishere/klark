import { useEffect, useMemo, useRef, useState, type PointerEvent as RPointerEvent } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { HubPane, IconBack, IconSidebar, paneAgent, paneCwd, workspaceLabel } from '@muthuishere/klark-hub-ui';
import { Menu } from '../components/Menu';
import { appPath, url } from '../lib/base';
import { slashCommandsFor } from '../lib/slash';
import { nextTheme, toggleSide, writeStore } from '../lib/theme';
import { transport } from '../lib/transport';
import { useMachines } from '../shell';
import { FileViewer } from './FileViewer';

const WIDTH_KEY = 'klark:filepanel:w';
const clampW = (w: number) => Math.max(320, Math.min(w, Math.round(window.innerWidth * 0.8)));

/** klark's own pane page: the shared HubPane, with klark's routes, menu and slash commands. */
export function PanePage() {
  const { machine = '', pane = '' } = useParams();
  const [q, setQ] = useSearchParams();
  const view = q.get('view') === 'terminal' ? 'terminal' : 'chat';
  const { items: machines } = useMachines();
  const nav = useNavigate();
  const m = machines.find((x) => x.machine.id === machine);
  const info = m?.tree?.panes?.find((p) => p.pane_id === pane);
  const session = info && m ? workspaceLabel(m.tree, info.workspace_id) : '';
  const agent = info ? paneAgent(info) : '';
  const commands = useMemo(() => slashCommandsFor(agent), [agent]);

  useEffect(() => { writeStore('lastpane', `${machine}\n${pane}`); }, [machine, pane]);

  // File links in the chat open in a preview panel beside it: the chat (and its scroll position) stays put.
  const [file, setFile] = useState<{ machine: string; path: string; pane: string } | null>(null);
  const [width, setWidth] = useState(() => { try { return clampW(Number(localStorage.getItem(WIDTH_KEY)) || Math.round(window.innerWidth * 0.45)); } catch { return 560; } });
  const dragging = useRef(false);
  useEffect(() => { setFile(null); }, [machine, pane]);
  useEffect(() => {
    if (!file) return;
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape' && !e.defaultPrevented) setFile(null); };
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, [file]);
  const onNavigate = (href: string, a: HTMLAnchorElement) => {
    const p = appPath(href);
    const m = p ? /^\/m\/([^/]+)\/f\?(.*)$/.exec(p.split('#')[0]) : null;
    if (p && m && (a.classList.contains('fpath') || m)) {
      const sp = new URLSearchParams(m[2]);
      setFile({ machine: decodeURIComponent(m[1]), path: sp.get('path') ?? '', pane: sp.get('pane') ?? pane });
      return true;
    }
    return false;
  };
  const drag = (e: RPointerEvent<HTMLDivElement>) => {
    dragging.current = true;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  };
  const move = (e: RPointerEvent<HTMLDivElement>) => { if (dragging.current) setWidth(clampW(window.innerWidth - e.clientX)); };
  const drop = () => { if (dragging.current) { dragging.current = false; try { localStorage.setItem(WIDTH_KEY, String(width)); } catch { /* ignore */ } } };

  const pane$ = (
    <HubPane
      transport={transport} machine={machine} pane={pane} info={info} online={m ? m.machine.online : true} session={session}
      view={view}
      onViewChange={(v) => { const n = new URLSearchParams(q); if (v === 'chat') n.delete('view'); else n.set('view', 'terminal'); setQ(n, { replace: true }); }}
      offlineText={<>Machine offline: run <code>klark hub connect</code> on it to send messages</>}
      commands={commands} onNavigate={onNavigate} offerHref={(o) => url(o.url)}
      leading={<>
        <button type="button" className="icon side-open" aria-label="Sidebar" title="Sidebar" onClick={toggleSide}><IconSidebar /></button>
        <Link className="icon back" to="/" aria-label="Back"><IconBack /></Link>
      </>}
      renderActions={({ view: v, searchOpen, toggleSearch, agent: ag, status, offline }) => (
        <Menu label="More">
          {v === 'chat' && <button type="button" className="menu-item" onClick={toggleSearch}>{searchOpen ? 'Close search' : 'Search in chat'}</button>}
          <button type="button" className="menu-item" onClick={() => nextTheme()}>Next theme</button>
          <div className="menu-info">
            <div>{ag || 'shell'} · {offline ? 'offline' : status || 'ready'}</div>
            <div>{machine}{session ? ' · ' + session : ''}</div>
            {info && paneCwd(info) && <div className="mono">{paneCwd(info)}</div>}
          </div>
        </Menu>
      )}
    />
  );
  if (!file) return pane$;
  return (
    <div className="pane-split">
      <div className="pane-main">{pane$}</div>
      <aside className="file-panel" style={{ width }} aria-label="File preview">
        <div className="fp-grip" role="separator" aria-orientation="vertical" aria-label="Resize preview" onPointerDown={drag} onPointerMove={move} onPointerUp={drop} />
        <FileViewer embed={{ ...file, onClose: () => setFile(null) }} />
      </aside>
    </div>
  );
}
