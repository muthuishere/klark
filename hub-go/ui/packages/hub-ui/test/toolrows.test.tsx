import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { buildRows, callVerb, groupPhrase, pairCalls, relPath } from '../src/chat';
import { ChatRow, CwdCtx } from '../src/components/ChatRow';
import { readerClass } from '../src/components/HubPane';
import type { ChatItem } from '../src/types';

const use = (id: string, extra: Partial<ChatItem>): ChatItem => ({ id, role: 'assistant', kind: 'tool_use', toolUseId: id, ...extra });
const res = (id: string, extra: Partial<ChatItem> = {}): ChatItem => ({ id: 'r' + id, role: 'tool', kind: 'tool_result', toolUseId: id, ok: true, ...extra });
const draw = (items: ChatItem[], cwd?: string) => {
  const row = buildRows(items)[0];
  return render(<CwdCtx.Provider value={cwd}><ChatRow row={row} /></CwdCtx.Provider>);
};

describe('tool rows built from the hub\'s op', () => {
  const edit = use('e1', { tool: 'Edit', op: 'edit', summary: '/work/app/src/a.go', path: '/work/app/src/a.go', diff: { files: [
    { path: '/work/app/src/a.go', kind: 'modified', added: 2, removed: 1, lines: ['@func main', ' keep', '-old', '+new', '+extra'] }] } });

  it('draws an edit as a diff with relative path, counts and coloured lines, with no raw JSON', () => {
    const { container } = draw([edit, res('e1', { text: 'updated' })], '/work/app');
    expect(container.querySelector('details.tool.op-edit')).not.toBeNull();
    expect(container.querySelector('summary .arg')?.textContent).toBe('src/a.go');
    expect(container.querySelector('summary .arg')).toHaveAttribute('title', '/work/app/src/a.go');
    expect(container.querySelector('summary .stat .add')?.textContent).toBe('+2');
    expect(container.querySelector('summary .stat .del')?.textContent).toBe('−1');
    expect(container.querySelectorAll('.dl.add')).toHaveLength(2);
    expect(container.querySelectorAll('.dl.del')).toHaveLength(1);
    expect(container.querySelector('.dl.hunk')?.textContent).toContain('func main');
    expect(container.textContent).not.toContain('"file_path"');
  });

  it('marks a diff the machine cut short', () => {
    const cut = { ...edit, diff: { ...edit.diff!, truncated: true } };
    draw([cut, res('e1')]);
    expect(screen.getByText(/cut this change short/)).toBeInTheDocument();
  });

  it('draws a todo list open by default, with done/total and struck-through completed items', () => {
    const todo = use('t1', { tool: 'TodoWrite', op: 'todo', todos: [
      { content: 'first', status: 'completed' }, { content: 'second', status: 'in_progress' }, { content: 'third', status: 'pending' }] });
    const { container } = draw([todo, res('t1', { text: 'Todos modified' })]);
    expect(container.querySelector('details.tool.op-todo')).toHaveAttribute('open');
    expect(container.querySelector('summary .stat')?.textContent).toBe('1/3');
    expect(container.querySelector('.td.completed .txt')?.textContent).toBe('first');
    expect(container.querySelector('.td.in_progress')).not.toBeNull();
    expect(container.textContent).not.toContain('Todos modified');
  });

  it('draws a shell call as "$ command" with its output', async () => {
    const run = use('r1', { tool: 'Bash', op: 'run', summary: 'go test ./...', command: 'go test ./...\necho hi' });
    const { container } = draw([run, res('r1', { text: 'PASS' })]);
    await userEvent.click(container.querySelector('summary')!);
    expect(container.querySelector('pre.cmd')?.textContent).toContain('go test ./...');
    expect(container.querySelector('summary .arg')?.textContent).toBe('go test ./...');
    expect(screen.getByText('PASS')).toBeInTheDocument();
  });

  it('draws an unknown tool as its name, a summary and a key/value list', async () => {
    const odd = use('o1', { tool: 'Frobnicate', op: 'other', label: 'Frobnicate', summary: 'the thing', args: [{ k: 'depth', v: '3' }, { k: 'mode', v: 'fast' }] });
    const { container } = draw([odd, res('o1', { text: 'done' })]);
    expect(container.querySelector('summary .t')?.textContent).toBe('Frobnicate');
    await userEvent.click(container.querySelector('summary')!);
    expect(container.querySelectorAll('.kv .kvr')).toHaveLength(2);
    expect(container.querySelector('.kv dt')?.textContent).toBe('depth');
  });

  it('phrases a group from the ops, so every agent gets the same labels', () => {
    const calls = pairCalls([
      use('a', { tool: 'apply_patch', op: 'edit', diff: { files: [{ path: 'x', kind: 'modified', added: 1, removed: 0 }, { path: 'y', kind: 'modified', added: 1, removed: 0 }] } }),
      use('b', { tool: 'edit', op: 'edit', diff: { files: [{ path: 'x', kind: 'modified', added: 1, removed: 0 }] } }),
      use('c', { tool: 'exec', op: 'run' }), use('d', { tool: 'exec', op: 'run' }),
      use('e', { tool: 'todo_write', op: 'todo' }),
      { id: 'th', kind: 'thinking', text: 'hm' },
      use('f', { tool: 'get_output', op: 'other', label: 'Read output' }),
    ]);
    expect(groupPhrase(calls)).toBe('Edited 2 files · Ran 2 commands · Updated todos · Read output · thought');
    expect(callVerb(calls[0])).toEqual(['Edited', 'file']);
  });

  it('shows a slash command as a command bubble', () => {
    const { container } = draw([{ id: 's', role: 'user', kind: 'text', op: 'slash', text: '/model opus' }]);
    expect(container.querySelector('.bubble.slash')?.textContent).toBe('/model opus');
  });

  it('relPath only strips the pane folder', () => {
    expect(relPath('/w/a/b.ts', '/w/a')).toBe('b.ts');
    expect(relPath('/w/ab/b.ts', '/w/a')).toBe('/w/ab/b.ts');
    expect(relPath('/x/y', undefined)).toBe('/x/y');
  });
});

describe('old-shaped rows (no op) are drawn as before', () => {
  it('keeps the plain tool row: JSON input and text result in tool-body blocks', () => {
    const { container } = draw([use('x', { tool: 'Bash', summary: 'ls', input: '{"command":"ls"}' }), res('x', { text: 'a b' })]);
    expect(container.querySelector('details.tool')).not.toHaveClass('op-run');
    expect(container.querySelectorAll('pre.tool-body')).toHaveLength(2);
    expect(container.querySelector('summary .t')?.textContent).toBe('Ran');
    expect(container.querySelector('.tb')).toBeNull();
  });
  it('phrases an old group by tool name', () => {
    const { container } = draw([use('1', { tool: 'Read', summary: '/a' }), res('1'), use('2', { tool: 'Bash', summary: 'ls' }), res('2')]);
    expect(container.querySelector('details.tools > summary .t')?.textContent).toBe('Read 1 file · Ran 1 command');
  });
});

describe('reader classes', () => {
  it('gives codex its own class', () => {
    expect(readerClass('codex')).toBe('codex');
    expect(readerClass('claude')).toBe('claude');
    expect(readerClass('devin')).toBe('devin');
  });
});
