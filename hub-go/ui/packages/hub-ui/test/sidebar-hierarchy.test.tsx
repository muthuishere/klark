import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Sidebar, buildHierarchy, hasHierarchy, memoryStorage, type MachineTree, type PaneInfo, type Tree } from '../src';

const pane = (id: string, ws: string, status = 'idle', label = 'n-' + id): PaneInfo => ({ pane_id: id, workspace_id: ws, agent: 'claude', agent_status: status, label, cwd: '/x/' + ws });
const tree: Tree = {
  workspaces: [
    { workspace_id: 'w1', label: 'klark', session: 'default', branch: 'master', ahead: 2, behind: 1, worktree: { repo_key: 'k', is_linked_worktree: false } },
    { workspace_id: 'w2', label: 'klark-fix', session: 'default', branch: 'fix-bug', ahead: 0, behind: 3, worktree_of: 'w1', worktree: { repo_key: 'k', is_linked_worktree: true } },
    { workspace_id: 'w3', label: 'klark-ui', session: 'default', branch: 'ui', ahead: 1, behind: 0, worktree_of: 'w1', worktree: { repo_key: 'k', is_linked_worktree: true } },
    { workspace_id: 'work/w4', label: 'work · site', session: 'work', branch: 'main' },
  ],
  panes: [pane('p1', 'w1'), pane('p2', 'w2', 'working'), pane('p3', 'w3'), pane('p4', 'work/w4', 'blocked')],
};
const items: MachineTree[] = [{ machine: { id: 'm', name: 'mac', online: true }, tree }];
const ids = (rows: { pane: PaneInfo }[]) => rows.map((r) => r.pane.pane_id);

describe('hierarchy model', () => {
  it('nests linked worktrees under their main checkout, per session', () => {
    const { machines, flat } = buildHierarchy(items, '', false);
    expect(machines).toHaveLength(1);
    expect(machines[0].sessions.map((s) => s.name).sort()).toEqual(['default', 'work']);
    const main = machines[0].sessions.find((s) => s.name === 'default')!.workspaces;
    expect(main.map((w) => w.label)).toEqual(['klark']);
    expect(main[0].trees.map((t) => t.label).sort()).toEqual(['klark-fix', 'klark-ui']);
    expect(main[0].count).toBe(3);
    expect(machines[0].sessions.find((s) => s.name === 'work')!.workspaces[0].label).toBe('site'); // session prefix stripped
    expect(flat).toHaveLength(4);
  });
  it('a match keeps its main repo, session and machine', () => {
    const { machines, flat } = buildHierarchy(items, 'fix', false);
    expect(ids(flat)).toEqual(['p2']);
    expect(machines).toHaveLength(1);
    expect(machines[0].sessions).toHaveLength(1);
    const ws = machines[0].sessions[0].workspaces;
    expect(ws.map((w) => w.label)).toEqual(['klark']);
    expect(ws[0].rows).toHaveLength(0);
    expect(ws[0].trees.map((t) => t.label)).toEqual(['klark-fix']);
  });
  it('is off when a machine sends none of the fields', () => {
    const old: Tree = { workspaces: [{ workspace_id: 'w1', label: 'a' }], panes: [pane('p1', 'w1')] };
    expect(hasHierarchy(old)).toBe(false);
    expect(buildHierarchy([{ machine: { id: 'o', name: 'old', online: true }, tree: old }], '', false).machines).toEqual([]);
  });
});

const rowCount = (c: HTMLElement) => c.querySelectorAll('.ent, .proj-head').length;

describe('Sidebar hierarchy UI (compact)', () => {
  it('one row per agent: a single-agent workspace is one row, no machine level for one machine, session labels for several', () => {
    const { container } = render(<Sidebar items={items} store={memoryStorage()} />);
    expect(container.querySelector('.machine-head')).toBeNull();
    const heads = [...container.querySelectorAll('.proj-head')].map((h) => h.textContent ?? '');
    expect(container.querySelector('.sess-head')).toBeNull(); // each session holds one workspace: flattened, name kept as prefix
    expect(heads).toHaveLength(1);
    expect(heads[0]).toContain('klark'); // the 'default' session name is noise and is not shown
    // repo with an agent and two worktrees: header with git badge; the worktrees (one agent each) collapse to rows
    expect(heads.some((h) => h.includes('klark') && h.includes('↑2') && h.includes('↓1'))).toBe(true);
    expect(container.querySelectorAll('.ent')).toHaveLength(4);
    expect(container.querySelectorAll('.ent .ent-sub')).toHaveLength(0);
    const fix = [...container.querySelectorAll('.ent')].find((e) => e.textContent?.includes('klark-fix'))!;
    expect(fix.textContent).toContain('↓3');
    expect(fix.classList.contains('nest')).toBe(true); // nesting is indentation plus a CSS guide line, no box-drawing glyphs
    expect(container.querySelectorAll('.ent .tl')).toHaveLength(0);
    expect(container.textContent).not.toMatch(/[└├]─/);
    expect(container.querySelector('.dot-working')).toBeTruthy();
    expect(container.querySelector('.dot-blocked')).toBeTruthy();
    // before: machine + 2 sessions + 2 workspaces + 2 worktrees = 7 headers and 4 agents x 2 lines = 15 rows; now 5
    expect(rowCount(container)).toBe(5);
  });
  it('flattens single-child levels recursively: machine > session > workspace > agent is one row, ancestors as a muted prefix', () => {
    const t: Tree = { workspaces: [{ workspace_id: 'a', label: 'repo-a', session: 'default' }], panes: [pane('pa', 'a')] };
    const t2: Tree = { workspaces: [{ workspace_id: 'b', label: 'repo-b', session: 'ops' }], panes: [pane('pb', 'b')] };
    const { container } = render(<Sidebar items={[{ machine: { id: 'm', name: 'mac', online: true }, tree: t }, { machine: { id: 'm2', name: 'box', online: true }, tree: t2 }]} store={memoryStorage()} />);
    expect(container.querySelectorAll('.proj-head')).toHaveLength(0);
    expect(container.querySelectorAll('.ent')).toHaveLength(2);
    expect([...container.querySelectorAll('.ws-pre')].map((e) => e.textContent).sort()).toEqual(['box · ops · repo-b', 'mac · repo-a']);
  });
  it('a main checkout holding only one worktree shows that worktree directly', () => {
    const t: Tree = { workspaces: [
      { workspace_id: 'a', label: 'repo', session: 'default' },
      { workspace_id: 'b', label: 'repo-fix', session: 'default', worktree_of: 'a' }], panes: [pane('p1', 'b'), pane('p2', 'b')] };
    const { container } = render(<Sidebar items={[{ machine: { id: 'm', name: 'mac', online: true }, tree: t }]} store={memoryStorage()} />);
    const heads = [...container.querySelectorAll('.proj-head')];
    expect(heads).toHaveLength(1);
    expect(heads[0].querySelector('.ws-pre')?.textContent).toBe('repo');
    expect(heads[0].querySelector('.proj-name')?.textContent).toBe('repo-fix');
  });
  it('collapses a single-agent workspace into the agent row', () => {
    const t: Tree = { workspaces: [{ workspace_id: 'a', label: 'repo-a', session: 'default', branch: 'x' }], panes: [pane('pa', 'a')] };
    const { container } = render(<Sidebar items={[{ machine: { id: 'm', name: 'mac', online: true }, tree: t }]} store={memoryStorage()} />);
    expect(container.querySelectorAll('.proj-head')).toHaveLength(0);
    expect(container.querySelectorAll('.ent')).toHaveLength(1);
    expect(container.querySelector('.ws-pre')?.textContent).toBe('repo-a');
    expect(container.querySelector('.ent-title')?.textContent).toContain('n-pa');
  });
  it('a workspace with several agents gets a header; indent stays 12px a level', () => {
    const t: Tree = { workspaces: [{ workspace_id: 'a', label: 'repo-a', session: 'default' }], panes: [pane('p1', 'a'), pane('p2', 'a')] };
    const { container } = render(<Sidebar items={[{ machine: { id: 'm', name: 'mac', online: true }, tree: t }]} store={memoryStorage()} />);
    expect(container.querySelectorAll('.ws-head')).toHaveLength(1);
    expect(container.querySelectorAll('.ent')).toHaveLength(2);
    expect((container.querySelector('.ent') as HTMLElement).style.marginLeft).toBe('12px');
  });
  it('shows the machine level once there are two machines', () => {
    const t: Tree = { workspaces: [{ workspace_id: 'a', label: 'repo-a', session: 'default' }], panes: [pane('pa', 'a')] };
    const two: MachineTree[] = [...items, { machine: { id: 'm2', name: 'box', online: true }, tree: t }];
    const { container } = render(<Sidebar items={two} store={memoryStorage()} />);
    expect(container.querySelectorAll('.machine-head')).toHaveLength(1); // 'box' holds one session with one workspace: flattened into a row
    expect([...container.querySelectorAll('.ws-pre')].map((e) => e.textContent)).toContain('box · repo-a');
  });
  it('search keeps ancestors (the repo) and Enter opens the match', async () => {
    const open = vi.fn();
    const { container } = render(<Sidebar items={items} store={memoryStorage()} onOpen={open} />);
    await userEvent.type(screen.getByLabelText('Search agents'), 'n-p2{Enter}');
    expect(open).toHaveBeenCalledWith('m', 'p2', expect.anything());
    const heads = [...container.querySelectorAll('.proj-head')].map((h) => h.textContent);
    expect(container.querySelectorAll('.ent')).toHaveLength(1);
    expect(container.querySelector('.ent .ws-pre')?.textContent).toBe('klark · klark-fix'); // ancestors kept as the prefix
    expect(heads).toHaveLength(0);
    expect(container.textContent).not.toContain('site');
  });
  it('folded state persists in the store', async () => {
    const store = memoryStorage();
    const { container } = render(<Sidebar items={items} store={store} />);
    await userEvent.click(container.querySelector('.ws-head')!);
    expect(store.get('folded')).toContain('w:m/w1');
  });
  it('falls back to folder groups for a machine without the fields, next to a new one', () => {
    const old: MachineTree = { machine: { id: 'o', name: 'old', online: true }, tree: { workspaces: [{ workspace_id: 'w9', label: 'legacy' }], panes: [pane('q1', 'w9')] } };
    const { container } = render(<Sidebar items={[...items, old]} store={memoryStorage()} />);
    expect(container.querySelectorAll('.ent')).toHaveLength(5);
    expect(container.textContent).toContain('w9');
    expect(container.querySelector('.machine-head')).toBeTruthy();
  });
});
