import { Navigate } from 'react-router-dom';
import { isAgent } from '@muthuishere/klark-hub-ui';
import { PageBar, useMachines } from '../shell';
import { paneHref } from '../components/AppSidebar';
import { readStore } from '../lib/theme';

export function Home() {
  const { items, loaded, error } = useMachines();
  const wide = typeof matchMedia === 'function' && !matchMedia('(max-width: 860px)').matches;
  const last = readStore('lastpane');
  if (wide && last) {
    const [m, p] = last.split('\n');
    const ok = items.some((i) => i.machine.id === m && i.tree?.panes?.some((x) => x.pane_id === p));
    if (ok) return <Navigate to={paneHref(m, p)} replace />;
  }
  const online = items.filter((i) => i.machine.online);
  const [title, text] = error && items.length === 0
    ? ['The hub is not answering', <>It may have been stopped. This page connects again by itself when the hub is back.</>]
    : !loaded || online.some((i) => i.loading) && !online.some((i) => i.tree)
      ? ['Loading agents…', null]
      : items.length === 0
        ? ['No machines yet', <>Run <code>klark hub connect</code> on a machine.</>]
        : online.length === 0
          ? ['No machine is online', <>Run <code>klark hub connect</code> on one of them.</>]
          : !online.some((i) => i.tree?.panes?.some(isAgent))
            ? ['No agents to show', <>The list on the left says why.</>]
            : ['Pick an agent', <>Choose a pane from the list to read its chat.</>];
  return (
    <main className="pane-app home-main">
      <PageBar title="klark" />
      <div className="pane-body home-main">
        <div className="home-empty">
          <div className="mark" aria-hidden="true">✻</div>
          <h1>{title}</h1>
          {text && <p className="muted">{text}</p>}
        </div>
      </div>
    </main>
  );
}
