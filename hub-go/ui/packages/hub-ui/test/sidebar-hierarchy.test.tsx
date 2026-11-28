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

describe('Sidebar hierarchy UI', () => {
  it('renders machine, session, repo, worktrees with tree lines, git badges and dots', () => {
    const { container } = render(<Sidebar items={items} store={memoryStorage()} />);
    const heads = [...container.querySelectorAll('.proj-head')].map((h) => h.textContent);
    expect(heads[0]).toContain('mac');
    expect(heads.some((h) => h?.includes('default'))).toBe(true);
    expect(heads.some((h) => h?.includes('klark') && h.includes('↑2') && h.includes('↓1'))).toBe(true);
    expect(heads.some((h) => h?.includes('klark-fix') && h.includes('↓3') && h.includes('└─') || h?.includes('klark-ui') && h.includes('↑1'))).toBe(true);
    expect(container.querySelectorAll('.ws-head.linked')).toHaveLength(2);
    expect(container.querySelector('.dot-working')).toBeTruthy();
    expect(container.querySelector('.dot-blocked')).toBeTruthy();
    expect(container.querySelectorAll('.ent .tl').length).toBe(4);
  });
  it('search keeps ancestors and Enter opens the match', async () => {
    const open = vi.fn();
    const { container } = render(<Sidebar items={items} store={memoryStorage()} onOpen={open} />);
    await userEvent.type(screen.getByLabelText('Search agents'), 'n-p2{Enter}');
    expect(open).toHaveBeenCalledWith('m', 'p2', expect.anything());
    const heads = [...container.querySelectorAll('.proj-head')].map((h) => h.textContent);
    expect(heads.some((h) => h?.includes('mac'))).toBe(true);
    expect(heads.some((h) => h?.includes('default'))).toBe(true);
    expect(container.querySelectorAll('.ent')).toHaveLength(1);
    expect(heads.some((h) => h?.includes('site'))).toBe(false);
  });
  it('falls back to folder groups for a machine without the fields, next to a new one', () => {
    const old: MachineTree = { machine: { id: 'o', name: 'old', online: true }, tree: { workspaces: [{ workspace_id: 'w9', label: 'legacy' }], panes: [pane('q1', 'w9')] } };
    const { container } = render(<Sidebar items={[...items, old]} store={memoryStorage()} />);
    expect(container.querySelectorAll('.ent')).toHaveLength(5);
    expect(container.textContent).toContain('x/w9'.split('/')[1]); // folder group name "w9"
    expect(container.querySelector('.machine-head')).toBeTruthy();
  });
});
