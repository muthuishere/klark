import { render } from '@testing-library/react';
import { Sidebar, memoryStorage, type MachineTree } from '../src';

const mt = (extra: MachineTree[] = []): MachineTree[] => [{ machine: { id: 'm', name: 'mac', online: true }, tree: { workspaces: [{ workspace_id: 'w', label: 'x' }], panes: [
  { pane_id: 'a', agent: 'claude', agent_status: 'blocked', label: 'fix the build', cwd: '/x/api' },
  { pane_id: 'b', agent: 'devin', agent_status: 'idle', label: 'docs pass', cwd: '/x/api' },
  { pane_id: 'c', agent: 'codex', agent_status: 'idle', label: 'solo', cwd: '/x/web' }] } }, ...extra];

describe('Sidebar legacy form', () => {
  it('second line is only agent (no machine for one machine, no folder repeat); needs-you sits on the right; a one-row folder is just the row', () => {
    const { container } = render(<Sidebar items={mt()} store={memoryStorage()} />);
    const subs = [...container.querySelectorAll('.ent-sub')].map((e) => e.textContent);
    expect(subs).toEqual(['claude', 'devin']);
    expect(container.querySelector('.ent .ent-time.needs')?.textContent).toBe('needs you');
    expect(container.querySelectorAll('.proj-head')).toHaveLength(1); // 'api' has two rows; 'web' has one: no header
    expect(container.textContent).not.toMatch(/[└├]─/);
  });
  it('names the machine once several are online', () => {
    const { container } = render(<Sidebar items={mt([{ machine: { id: 'n', name: 'box', online: true }, tree: { panes: [] } }])} store={memoryStorage()} />);
    expect(container.querySelector('.ent-sub')?.textContent).toBe('claude · mac');
  });
});
