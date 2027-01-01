import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Sidebar, agentKind, buildHierarchy, groupRows, memoryStorage, parseKinds, type MachineTree, type PaneInfo, type Tree } from '../src';

const pane = (id: string, agent: string, cwd = '/x/api', status = 'idle', ws = 'w'): PaneInfo => ({ pane_id: id, workspace_id: ws, agent, agent_status: status, label: 'job ' + id, cwd });
const legacy = (...panes: PaneInfo[]): MachineTree[] => [{ machine: { id: 'm', name: 'mac', online: true }, tree: { workspaces: [{ workspace_id: 'w', label: 'x' }], panes } }];
const mixed = () => legacy(pane('c1', 'claude'), pane('c2', 'claude', '/x/web'), pane('x1', 'codex'), pane('o1', 'opencode', '/x/ops', 'blocked'));

const chipBar = () => screen.queryByRole('group', { name: 'Filter by agent' });
const chip = (label: string) => within(chipBar()!).getByRole('button', { name: new RegExp('^' + label + ', ') });
const names = () => within(chipBar()!).getAllByRole('button').map((b) => b.getAttribute('aria-label') ?? b.textContent);
const listed = (c: HTMLElement) => [...c.querySelectorAll('.side-list .ent[data-pane]')].map((e) => e.getAttribute('data-pane')).sort();
const said = (c: HTMLElement) => [...c.querySelectorAll('.side-list .empty')].map((e) => e.textContent);
const search = () => screen.getByLabelText('Search agents');
const recentTab = () => userEvent.click(screen.getByRole('tab', { name: 'Recent' }));

describe('Sidebar agent filter', () => {
  it('picks one, then several, unpicks, and clears', async () => {
    const store = memoryStorage();
    const { container } = render(<Sidebar items={mixed()} store={store} />);
    expect(names()).toEqual(['Claude, 2', 'Codex, 1', 'OpenCode, 1, needs you']);
    await userEvent.click(chip('Codex'));
    expect(chip('Codex')).toHaveAttribute('aria-pressed', 'true');
    expect(listed(container)).toEqual(['x1']);
    await userEvent.click(chip('Claude'));
    expect(listed(container)).toEqual(['c1', 'c2', 'x1']);
    expect(chip('Claude')).toHaveAccessibleName('Claude, 2'); // counts ignore the pick
    await userEvent.click(chip('Codex'));
    expect(listed(container)).toEqual(['c1', 'c2']);
    await userEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(listed(container)).toEqual(['c1', 'c2', 'o1', 'x1']);
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
    expect(store.get('kinds')).toBeFalsy();
  });

  it('works with search, and on Recent', async () => {
    const store = memoryStorage();
    store.set('recent', 'm/c1\t3\nm/x1\t2\nm/c2\t1');
    const { container } = render(<Sidebar items={mixed()} store={store} />);
    await userEvent.click(chip('Claude'));
    await userEvent.type(search(), 'job c2');
    expect(listed(container)).toEqual(['c2']);
    await userEvent.clear(search());
    await userEvent.type(search(), 'job x1');
    expect(said(container)).toEqual(['No match.']);
    await userEvent.clear(search());
    await recentTab();
    expect(listed(container)).toEqual(['c1', 'c2']);
    await userEvent.type(search(), 'web');
    expect(listed(container)).toEqual(['c2']);
    await userEvent.clear(search());
    await userEvent.click(chip('Claude'));
    await userEvent.click(chip('OpenCode'));
    expect(listed(container)).toEqual([]);
    expect(said(container)).toEqual(['No recently opened OpenCode agents.']);
  });

  it('is remembered across a remount', async () => {
    const store = memoryStorage();
    const first = render(<Sidebar items={mixed()} store={store} />);
    await userEvent.click(chip('Codex'));
    first.unmount();
    const { container } = render(<Sidebar items={mixed()} store={store} />);
    expect(chip('Codex')).toHaveAttribute('aria-pressed', 'true');
    expect(listed(container)).toEqual(['x1']);
  });

  it('keeps a 0 chip for a picked kind with none running, says so, and offers Clear', async () => {
    const store = memoryStorage();
    store.set('kinds', 'karya\ndevin');
    const items = mixed();
    items.push({ machine: { id: 'off', name: 'old', online: false } });
    const { container } = render(<Sidebar items={items} store={store} />);
    expect(chip('Karya')).toHaveAccessibleName('Karya, 0');
    expect(said(container)).toEqual(['No Karya or Devin agents are running.']);
    expect(container.textContent).not.toContain('Offline machines');
    await userEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(listed(container)).toHaveLength(4);
    expect(container.textContent).toContain('Offline machines');
  });

  it('shows no chips for one kind, and nothing of the pick while there are no machines', () => {
    const one = render(<Sidebar items={legacy(pane('c1', 'claude'), pane('c2', 'claude'))} store={memoryStorage()} />);
    expect(chipBar()).toBeNull();
    one.unmount();
    const store = memoryStorage();
    store.set('kinds', 'codex');
    const { container } = render(<Sidebar items={[]} store={store} />);
    expect(chipBar()).toBeNull();
    expect(said(container)).toEqual(['No machines are linked yet.']);
    expect(store.get('kinds')).toBe('codex');
  });

  it('does not claim that none are running while a machine still loads', () => {
    const store = memoryStorage();
    store.set('kinds', 'codex');
    const { container } = render(<Sidebar items={[{ machine: { id: 'm', name: 'mac', online: true }, loading: true }]} store={store} />);
    expect(said(container)).toEqual(['Loading the agents on mac…']);
  });

  it('dots a kind that needs you, picked or not, also in its name', async () => {
    render(<Sidebar items={mixed()} store={memoryStorage()} />);
    await userEvent.click(chip('Claude'));
    expect(chip('OpenCode')).toHaveAccessibleName('OpenCode, 1, needs you');
    expect(chip('OpenCode').querySelector('.need')).not.toBeNull();
    expect(chip('Claude').querySelector('.need')).toBeNull();
  });

  it('covers agy, karya, devin, other and shell; a status-only pane is Other', async () => {
    const store = memoryStorage();
    const bare: PaneInfo = { pane_id: 's', agent_status: 'working', label: 'job s', cwd: '/x/api' };
    const shell: PaneInfo = { pane_id: 'sh', label: 'job sh', cwd: '/x/api' };
    const { container } = render(<Sidebar items={legacy(pane('a', 'agy'), pane('k', 'Karya'), pane('d', 'devin'), pane('g', 'gemini'), bare, shell)} store={store} />);
    expect(names()).toEqual(['agy, 1', 'Karya, 1', 'Devin, 1', 'Other, 2']);
    for (const [label, ids] of [['agy', ['a']], ['Karya', ['k']], ['Devin', ['d']], ['Other', ['g', 's']]] as const) {
      await userEvent.click(chip(label));
      expect(listed(container)).toEqual(ids);
      await userEvent.click(chip(label));
    }
    const all = screen.getByLabelText('Show all panes');
    await userEvent.click(all);
    await userEvent.click(chip('Shell'));
    expect(listed(container)).toEqual(['sh']);
    // With the toggle off the 'shell' pick is not applied and has no chip, but it stays stored, also through other taps.
    await userEvent.click(all);
    expect(listed(container)).toEqual(['a', 'd', 'g', 'k', 's']);
    expect(within(chipBar()!).queryByRole('button', { name: /^Shell/ })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
    await userEvent.click(chip('agy'));
    expect(listed(container)).toEqual(['a']);
    expect(parseKinds(store.get('kinds'))).toEqual(new Set(['agy', 'shell']));
  });

  it('words the empty list for shells and other', () => {
    const store = memoryStorage();
    store.set('showall', '1');
    store.set('kinds', 'other\nshell');
    const { container } = render(<Sidebar items={legacy(pane('c1', 'claude'))} store={store} />);
    expect(said(container)).toEqual(['No other agents or shells are running.']);
  });

  it('Enter opens the top filtered match', async () => {
    const open = vi.fn();
    render(<Sidebar items={mixed()} store={memoryStorage()} onOpen={open} />);
    await userEvent.click(chip('Codex'));
    await userEvent.type(search(), 'job{Enter}');
    expect(open).toHaveBeenCalledWith('m', 'x1', expect.anything());
  });
});

const tree: Tree = {
  workspaces: [
    { workspace_id: 'w1', label: 'klark', session: 'default' },
    { workspace_id: 'w2', label: 'klark-fix', session: 'default', worktree_of: 'w1' },
    { workspace_id: 'w3', label: 'klark-ui', session: 'default', worktree_of: 'w1' },
    { workspace_id: 'w4', label: 'site', session: 'work' },
  ],
  panes: [pane('p1', 'claude', '/x', 'idle', 'w1'), pane('p2', 'codex', '/x', 'idle', 'w2'), pane('p3', 'claude', '/x', 'idle', 'w3'), pane('p4', 'opencode', '/x', 'blocked', 'w4')],
};
const hier: MachineTree[] = [{ machine: { id: 'm', name: 'mac', online: true }, tree }];

describe('Sidebar agent filter, hierarchy', () => {
  it('drops empty worktrees, workspaces and sessions', async () => {
    const { container } = render(<Sidebar items={hier} store={memoryStorage()} />);
    expect(names()).toEqual(['Claude, 2', 'Codex, 1', 'OpenCode, 1, needs you']);
    await userEvent.click(chip('Codex'));
    expect(listed(container)).toEqual(['p2']);
    expect(container.querySelectorAll('.proj-head')).toHaveLength(0);
    expect(container.querySelector('.ws-pre')?.textContent).toBe('klark · klark-fix');
    await userEvent.click(chip('Codex'));
    await userEvent.click(chip('OpenCode'));
    expect(listed(container)).toEqual(['p4']);
    expect(container.textContent).not.toContain('klark');
    await userEvent.type(search(), 'nothing');
    expect(said(container)).toEqual(['No match.']);
  });

  it('applies on Recent, and Enter opens the top filtered match', async () => {
    const open = vi.fn();
    const store = memoryStorage();
    store.set('recent', 'm/p1\t3\nm/p3\t2\nm/p2\t1');
    const { container } = render(<Sidebar items={hier} store={store} onOpen={open} />);
    await userEvent.click(chip('Codex'));
    await userEvent.type(search(), 'job{Enter}');
    expect(open).toHaveBeenLastCalledWith('m', 'p2', expect.anything());
    await userEvent.clear(search());
    await recentTab();
    expect(listed(container)).toEqual(['p2']);
    await userEvent.type(search(), '{Enter}');
    expect(open).toHaveBeenLastCalledWith('m', 'p2', expect.anything());
  });

  it('filters the models too, and existing calls are unchanged', () => {
    const codex = buildHierarchy(hier, '', false, new Set(['codex']));
    expect(codex.flat.map((r) => r.pane.pane_id)).toEqual(['p2']);
    expect(codex.machines[0].sessions.map((s) => s.name)).toEqual(['default']);
    expect(buildHierarchy(hier, '', false, new Set()).flat).toHaveLength(4);
    expect(buildHierarchy(hier, '', false).flat).toHaveLength(4);
    const rows = tree.panes!.map((p) => ({ machineId: 'm', machineName: 'mac', pane: p, session: '' }));
    expect(groupRows(rows, '', false, new Set(['claude'])).flatMap((g) => g.rows)).toHaveLength(2);
    expect(agentKind({ pane_id: 'z', agent_status: 'idle' })).toBe('other');
    expect(agentKind({ pane_id: 'z' })).toBe('shell');
    expect([...parseKinds('codex\nbogus\n')]).toEqual(['codex']);
  });
});
