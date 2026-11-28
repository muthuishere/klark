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
  it('orders recent first with no search, and highlights matches', () => {
    const recent = touchRecent(touchRecent({}, 'm', 'beta', 100), 'm', 'gamma', 200);
    expect(names(groupRows(rows, '', false, recent))[0]).toBe('gamma');
    expect(groupRows(rows, '', false, recent).map((g) => g.name)).toEqual(['api', 'web', 'docs']);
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
