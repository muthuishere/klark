// Realistic fixtures for the dev mock API (shapes follow hub-go/API.md and the machine's session.snapshot).
export const machines = [
  { id: 'macbook', name: 'macbook', online: true, version: '0.9.5.6', protocol: 5, lastSeen: new Date().toISOString() },
  { id: 'build-box', name: 'build-box', online: true, version: '0.9.5.6', protocol: 5, lastSeen: new Date().toISOString() },
  { id: 'old-laptop', name: 'old-laptop', online: false, version: '0.9.4', protocol: 4, lastSeen: '2026-11-01T09:12:00Z' },
];

export const trees: Record<string, unknown> = {
  macbook: {
    // sends the hierarchy fields (session, branch, worktree_of): the modern tree. 'build-box' below stays legacy-shaped on purpose.
    workspaces: [
      { workspace_id: 'w1', label: 'klark', number: 1, session: 'default', branch: 'master', ahead: 2, behind: 0 },
      { workspace_id: 'w2', label: 'reqsume', number: 2, session: 'default', branch: 'main' },
      { workspace_id: 'w3', label: 'klark-fix', number: 3, session: 'default', branch: 'fix/sidebar', ahead: 1, behind: 3, worktree_of: 'w1' },
    ],
    tabs: [{ tab_id: 't1', workspace_id: 'w1', label: 'agents', number: 1 }, { tab_id: 't2', workspace_id: 'w2', label: 'main', number: 1 }, { tab_id: 't3', workspace_id: 'w3', label: 'agents', number: 1 }],
    panes: [
      { pane_id: 'p1', workspace_id: 'w1', tab_id: 't1', label: 'hub rewrite', agent: 'claude', agent_status: 'working', cwd: '/Users/me/code/klark', focused: true },
      { pane_id: 'p2', workspace_id: 'w1', tab_id: 't1', title: 'zsh', agent: 'devin', agent_status: 'blocked', cwd: '/Users/me/code/klark' },
      { pane_id: 'p3', workspace_id: 'w2', tab_id: 't2', agent: 'codex', agent_status: 'idle', cwd: '/Users/me/code/reqsume' },
      { pane_id: 'p4', workspace_id: 'w2', tab_id: 't2', title: 'zsh', cwd: '/Users/me/code/reqsume' },
      { pane_id: 'p5', workspace_id: 'w1', tab_id: 't1', label: 'long transcript', agent: 'claude', agent_status: 'idle', cwd: '/Users/me/code/klark/docs' },
      { pane_id: 'p7', workspace_id: 'w3', tab_id: 't3', label: 'sidebar polish', agent: 'opencode', agent_status: 'working', cwd: '/Users/me/code/klark-fix' },
      { pane_id: 'p6', workspace_id: 'w1', tab_id: 't1', label: 'synthetic tools', agent: 'claude', agent_status: 'idle', cwd: '/Users/me/code/klark' },
      { pane_id: 'p8', workspace_id: 'w1', tab_id: 't1', label: 'compare layouts', agent: 'agy', agent_status: 'idle', cwd: '/Users/me/code/klark' },
      { pane_id: 'p9', workspace_id: 'w1', tab_id: 't1', label: 'quickstart draft', agent: 'karya', agent_status: 'idle', cwd: '/Users/me/code/klark/docs' },
    ],
  },
  'build-box': {
    workspaces: [{ workspace_id: 'w1', label: 'ci', number: 1 }],
    tabs: [{ tab_id: 't1', workspace_id: 'w1', label: 'jobs', number: 1 }],
    panes: [{ pane_id: 'p1', workspace_id: 'w1', tab_id: 't1', label: 'release', agent: 'claude', agent_status: 'idle', cwd: '/srv/build/klark' }],
  },
  'old-laptop': { workspaces: [], tabs: [], panes: [] },
};

let n = 0;
const id = () => 'i' + ++n;
const t = (min: number) => new Date(Date.now() - min * 60000).toISOString();
const code = (lang: string, body: string) => `<div class="codeblk"><div class="code-head"><span>${lang}</span><button type="button" class="copy">Copy</button></div><pre><code data-lang="${lang}">${body}</code></pre></div>`;
const path = (m: string, p: string, file: string) => `<a class="fpath" href="m/${m}/f?path=${encodeURIComponent(file)}&amp;pane=${p}">${file}</a>`;

export function chatFor(machine: string, pane: string) {
  if (pane === 'p5') {
    const rows = [];
    for (let i = 0; i < 600; i++) {
      rows.push({ id: id(), role: 'user', kind: 'user', text: `Question ${i + 1}: what does step ${i + 1} do?`, time: t(1200 - i) });
      rows.push({ id: id(), role: 'assistant', kind: 'text', html: `<p>Step ${i + 1} reads the queue, then ${i % 3 === 0 ? 'writes a row' : 'acks it'}. ${'More detail. '.repeat(1 + (i % 6))}</p>`, time: t(1200 - i) });
    }
    return { rows, rev: 'long' };
  }
  if (pane === 'p6') return { rows: syntheticTools(), rev: 1 };
  if (pane === 'p4') {
    return { rows: [
      { id: id(), role: 'user', kind: 'command', text: 'go test ./...', time: t(8) },
      { id: id(), role: 'assistant', kind: 'output', html: 'ok  \tklark/hub-go/internal/server\t0.412s\n<span class="af2">PASS</span>', lines: 2, time: t(8) },
    ], rev: 1 };
  }
  return { rows: [
    { id: id(), role: 'user', kind: 'user', text: 'Port the Blazor hub to Go and React. Keep the Paper theme.', time: t(42) },
    { id: id(), role: 'assistant', kind: 'thinking', text: 'Plan: contract first, then the API, then the UI.', time: t(41) },
    { id: id(), role: 'assistant', kind: 'tool_use', tool: 'Read', summary: '/Users/me/code/klark/hub-go/API.md', input: '{"file_path":"/Users/me/code/klark/hub-go/API.md"}', toolUseId: 'a', time: t(41) },
    { id: id(), role: 'assistant', kind: 'tool_result', tool: 'Read', text: '# klarkhub (Go + React) contract\n...', ok: true, toolUseId: 'a', time: t(41) },
    { id: id(), role: 'assistant', kind: 'tool_use', tool: 'Grep', summary: 'SlashCommands', toolUseId: 'b', time: t(40) },
    { id: id(), role: 'assistant', kind: 'tool_result', tool: 'Grep', text: 'hub/Services/SlashCommands.cs:12', ok: true, toolUseId: 'b', time: t(40) },
    { id: id(), role: 'assistant', kind: 'text', time: t(39), html:
      `<h2>Where this stands</h2><p>The contract is in ${path(machine, pane, '/Users/me/code/klark/hub-go/API.md')}. Next, the shape of the <code>chat</code> endpoint:</p>` +
      code('json', '{ "rows": [ { "id": "i1", "role": "user", "kind": "user", "text": "hi" } ], "rev": 3 }') +
      '<ul><li>Windowed chat rows</li><li>Composer with <code>/</code> autocomplete</li></ul><table><thead><tr><th>Area</th><th>Owner</th></tr></thead><tbody><tr><td>API</td><td>backend</td></tr><tr><td>UI</td><td>frontend</td></tr></tbody></table>' },
    { id: id(), role: 'assistant', kind: 'tool_use', tool: 'Bash', summary: 'go test ./...', toolUseId: 'c', time: t(5) },
    { id: id(), role: 'assistant', kind: 'tool_result', tool: 'Bash', text: 'FAIL klark/hub-go/internal/server', ok: false, toolUseId: 'c', time: t(5) },
    { id: id(), role: 'user', kind: 'user', text: 'Fix the failing test, then run it again.', time: t(4) },
  ], rev: 1, offers: pane === 'p1' ? [{ id: 'o1', name: 'design-notes.pdf', size: 482113, mime: 'application/pdf', url: 'api/offers/o1' }] : [] };
}

// Synthetic rows for tool kinds no real session has (checked 2026-12-23: no Claude TodoWrite or MultiEdit anywhere in
// ~/.claude*/projects). They carry the fields the hub's chat package would add (op, diff, todos, args).
function syntheticTools() {
  const cwd = '/Users/me/code/klark';
  let k = 0;
  const call = (tool: string, op: string, extra: Record<string, unknown>, result?: { text?: string; ok?: boolean }) => {
    const tid = 'syn' + ++k;
    return [
      { id: id(), role: 'assistant', kind: 'tool_use', tool, op, toolUseId: tid, time: t(30 - k), ...extra },
      ...(result ? [{ id: id(), role: 'tool', kind: 'tool_result', toolUseId: tid, ok: result.ok ?? true, text: result.text, time: t(30 - k) }] : []),
    ];
  };
  return [
    { id: id(), role: 'user', kind: 'user', text: 'Plan the cleanup, apply it, and show me the result.', time: t(40) },
    ...call('TodoWrite', 'todo', { todos: [
      { content: 'Find every caller of the old helper', status: 'completed' },
      { content: 'Rename it and update the callers', status: 'in_progress' },
      { content: 'Run the test suite', status: 'pending' },
      { content: 'Write the changelog entry', status: 'pending' }] }, { text: 'Todos have been modified successfully.' }),
    ...call('MultiEdit', 'edit', { summary: `${cwd}/hub-go/chat/items.go`, path: `${cwd}/hub-go/chat/items.go`, lang: 'go', diff: { files: [{
      path: `${cwd}/hub-go/chat/items.go`, kind: 'modified', added: 4, removed: 2, lines: [
        '@func summarize', ' var summaryKeys = []string{"command", "file_path", "path",', '-\t"pattern", "url"}', '+\t"pattern", "url", "query"}', '@',
        ' func boolOf(v any) bool { b, _ := v.(bool); return b }', '+', '+// strOf is the string at v, or "".', '+func strOf(v any) string { s, _ := v.(string); return s }', '-func strOf(v any) string { return fmt.Sprint(v) }'] }] } },
      { text: 'The file has been updated.' }),
    ...call('Write', 'write', { summary: `${cwd}/docs/notes.md`, path: `${cwd}/docs/notes.md`, lang: 'markdown', diff: { files: [{
      path: `${cwd}/docs/notes.md`, kind: 'created', added: 3, removed: 0, lines: ['+# Notes', '+', '+Renamed the helper; see the changelog.'] }] } }, { text: 'File created successfully.' }),
    ...call('apply_patch', 'edit', { summary: `${cwd}/src/api.rs`, path: `${cwd}/src/api.rs`, truncated: true, diff: { truncated: true, files: [{
      path: `${cwd}/src/api.rs`, kind: 'modified', added: 2, removed: 1, lines: ['@fn handle', '-    old_call();', '+    new_call();', '+    log();'] }] } }, { text: 'Applied.' }),
    ...call('Bash', 'run', { summary: 'task check', command: 'task check 2>&1 | tail -20' }, { text: 'ok  \tklark/hub-go/chat\t0.4s\nPASS', ok: true }),
    ...call('Frobnicate', 'other', { label: 'Frobnicate', summary: 'the unknown thing', args: [{ k: 'depth', v: '3' }, { k: 'mode', v: 'fast' }, { k: 'target', v: 'everything that matches' }] }, { text: 'frobnicated 3 things' }),
    { id: id(), role: 'assistant', kind: 'thinking', text: 'The patch was cut; I will re-read the file before the next edit.', time: t(2) },
    { id: id(), role: 'assistant', kind: 'text', time: t(1), html: '<p>Done. A highlighted block:</p><div class="codeblk"><div class="code-head"><span>go</span><button type="button" class="copy">Copy</button></div><pre><code class="hljs language-go" data-lang="go"><span class="hljs-keyword">func</span> <span class="hljs-title function_">main</span>() {\n\tfmt.Println(<span class="hljs-string">&#34;hi&#34;</span>)\n}</code></pre></div>' },
  ];
}

export const files: Record<string, { meta: Record<string, unknown>; body: string; html?: string }> = {
  '/Users/me/code/klark/hub-go/API.md': {
    meta: { path: '/Users/me/code/klark/hub-go/API.md', name: 'API.md', view: 'markdown', size_label: '4.1 KB', lines: 6, lang: 'markdown' },
    body: '# klarkhub contract\n\nOne binary, one container.\n\n- `GET /api/machines`\n- `GET /api/auth/me`\n',
    html: '<h1>klarkhub contract</h1><p>One binary, one container.</p><ul><li><code>GET /api/machines</code></li><li><code>GET /api/auth/me</code></li></ul>',
  },
  '/Users/me/code/klark/hub-go/cmd/main.go': {
    meta: { path: '/Users/me/code/klark/hub-go/cmd/main.go', name: 'main.go', view: 'code', size_label: '120 B', lines: 5, lang: 'go' },
    body: 'package main\n\nfunc main() {\n\tprintln("klarkhub")\n}\n',
  },
};

export const messages = [
  { ts: new Date(Date.now() - 600000).toISOString(), from: 'macbook/klark/claude', to: 'build-box/ci/claude', text: 'Release 0.9.5.7 is ready for the build.', ok: true, sender: 'macbook/klark/claude' },
  { ts: new Date(Date.now() - 300000).toISOString(), from: 'alice', to: 'macbook/klark/devin', text: 'Please look at the failing test.', ok: false, error: 'agent not found' },
];
