import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Sidebar, groupRows, highlight, matchScore, memoryStorage, parseRecent, touchRecent, type MachineTree, type Row } from '../src';

const mk = (id: string, cwd: string, agent = 'claude', status = 'idle'): Row => ({ machineId: 'm', machineName: 'mac', session: 's', pane: { pane_id: id, agent, agent_status: status, cwd, label: 'n-' + id } });
const rows = [mk('alpha', '/x/api'), mk('beta', '/x/web'), mk('gamma', '/x/api'), mk('alphabet', '/x/docs')];
const names = (gs: ReturnType<typeof groupRows>) => gs.flatMap((g) => g.rows.map((r) => r.pane.pane_id));

describe('sidebar search model', () => {
  it('filtering keeps each match inside its folder group', () => {
    const gs = groupRows(rows, 'gamma', false);
    expect(gs.map((g) => g.name)).toEqual(['api']);
    expect(names(gs)).toEqual(['gamma']);
  });
  it('ranks exact > prefix > substring > fuzzy', () => {
    expect(matchScore('n-alpha', 'n-alpha')).toBeGreaterThan(matchScore('alphabet', 'alpha'));
    expect(matchScore('alphabet', 'alpha')).toBeGreaterThan(matchScore('xalpha', 'alpha'));
    expect(matchScore('xalpha', 'alpha')).toBeGreaterThan(matchScore('a-l-p-h-a', 'alpha'));
    expect(matchScore('nothing', 'alpha')).toBe(0);
    const plain = (id: string, cwd: string) => { const r = mk(id, cwd); r.pane.label = id; return r; };
    expect(names(groupRows([plain('xalpha', '/x/a'), plain('alphabet', '/x/b'), plain('alpha', '/x/c')], 'alpha', false))).toEqual(['alpha', 'alphabet', 'xalpha']);
  });
  it('keeps the natural order with no search, and highlights matches', () => {
    expect(groupRows(rows, '', false).map((g) => g.name)).toEqual(['api', 'web', 'docs']);
    expect(names(groupRows(rows, '', false))).toEqual(['alpha', 'gamma', 'beta', 'alphabet']);
    expect(touchRecent({}, 'm', 'a', 5)).toEqual({ 'm/a': 5 });
    expect(parseRecent('m/a\t5\nbad')).toEqual({ 'm/a': 5 });
    expect(highlight('alphabet', ['pha'])).toEqual([{ text: 'al', hit: false }, { text: 'pha', hit: true }, { text: 'bet', hit: false }]);
  });
});

describe('Sidebar search UI', () => {
  const items: MachineTree[] = [{ machine: { id: 'm', name: 'mac', online: true }, tree: { panes: rows.map((r) => r.pane) } }];
  it('Enter opens the top match, Esc clears, recents persist', async () => {
    const open = vi.fn();
    const store = memoryStorage();
    render(<Sidebar items={items} store={store} onOpen={open} />);
    const box = screen.getByLabelText('Search agents');
    await userEvent.type(box, 'alphab{Enter}');
    expect(open).toHaveBeenCalledWith('m', 'alphabet', expect.anything());
    expect(store.get('recent')).toContain('m/alphabet\t');
    expect(document.querySelector('mark')).toBeTruthy();
    await userEvent.keyboard('{Escape}');
    expect(box).toHaveValue('');
  });
});

describe('Sidebar tabs: stable order, persisted state', () => {
  const items: MachineTree[] = [{ machine: { id: 'm', name: 'mac', online: true }, tree: { panes: rows.map((r) => r.pane) } }];
  const order = () => [...document.querySelectorAll('.side-list .ent-title')].map((e) => e.textContent!.replace(e.querySelector('.ws-pre')?.textContent ?? '', ''));
  const seed = () => { const store = memoryStorage(); store.set('recent', 'm/beta\t200\nm/gamma\t100'); return store; };
  it('clicking a row in All or in Recent reorders neither list', async () => {
    const store = seed();
    render(<Sidebar items={items} store={store} onOpen={vi.fn()} />);
    const all0 = order();
    await userEvent.click(screen.getByText('n-alphabet'));
    expect(order()).toEqual(all0);
    await userEvent.click(screen.getByRole('tab', { name: 'Recent' }));
    expect(order()).toEqual(['n-alphabet', 'n-beta', 'n-gamma']); // snapshot at tab open, newest first
    await userEvent.click(screen.getByText('n-gamma'));
    expect(order()).toEqual(['n-alphabet', 'n-beta', 'n-gamma']);
    expect(store.get('recent')).toContain('m/gamma\t'); // recorded, shown on next open
    await userEvent.click(screen.getByRole('tab', { name: 'All' }));
    expect(order()).toEqual(all0);
  });
  it('the tab and collapsed groups survive a remount; search narrows Recent in place', async () => {
    const store = seed();
    const first = render(<Sidebar items={items} store={store} />);
    await userEvent.click(screen.getByRole('tab', { name: 'Recent' }));
    first.unmount();
    render(<Sidebar items={items} store={store} />);
    expect(screen.getByRole('tab', { name: 'Recent' })).toHaveAttribute('aria-selected', 'true');
    expect(order()).toEqual(['n-beta', 'n-gamma']);
    await userEvent.type(screen.getByLabelText('Search agents'), 'gam');
    expect(order()).toEqual(['n-gamma']);
  });
  it('collapsed state persists', async () => {
    const store = memoryStorage();
    const first = render(<Sidebar items={items} store={store} />);
    await userEvent.click(screen.getByRole('button', { name: /api/ }));
    expect(screen.queryByText('n-alpha')).toBeNull();
    first.unmount();
    render(<Sidebar items={items} store={store} />);
    expect(screen.queryByText('n-alpha')).toBeNull();
    expect(screen.getByText('n-beta')).toBeTruthy();
  });
  it('a reload keeps the open agent highlighted without reordering', () => {
    const { container } = render(<Sidebar items={items} store={memoryStorage()} current={{ machine: 'm', pane: 'beta' }} />);
    expect(container.querySelector('.ent.cur .ent-title')?.textContent).toContain('n-beta');
    expect(order()).toEqual(['n-alpha', 'n-gamma', 'n-beta', 'n-alphabet']);
  });
  it('css never allows sideways scroll', () => {
    const css = readFileSync(resolve(__dirname, '../style.css'), 'utf8');
    expect(css).toMatch(/\.side-list \{[^}]*overflow-x: hidden/);
    expect(css).toMatch(/\.ent-title \{[^}]*text-overflow: ellipsis/);
    expect(css).toMatch(/\.ent > \* \{ min-width: 0/);
  });
});
