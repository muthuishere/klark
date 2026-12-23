import { useContext, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { callVerb, opIcon, relPath, type ToolCall } from '../chat';
import type { Arg, Diff, DiffFile, Todo } from '../types';
import { CwdCtx, Details, FileHrefCtx, OpenCtx } from './ctx';

const fmt = (t?: string) => (t ? new Date(t).toLocaleString() : undefined);

/** A box capped in height with a "Show all" toggle (no scrollbar of its own, so it never fights the page's scroll). */
export function Capped({ id, max, children }: { id: string; max: number; children: ReactNode }) {
  const o = useContext(OpenCtx);
  const ref = useRef<HTMLDivElement>(null);
  const [over, setOver] = useState(false);
  const [, bump] = useState(0);
  const full = o.has('m:' + id);
  useLayoutEffect(() => { const el = ref.current; if (el) setOver(el.scrollHeight > max + 6); });
  return (
    <div className="capwrap">
      <div ref={ref} className={'capped' + (full ? ' full' : over ? ' fade' : '')} style={full ? undefined : { maxHeight: max }}>{children}</div>
      {(over || full) && <button type="button" className="more" onClick={() => { o.set('m:' + id, !full); bump((n) => n + 1); }}>{full ? 'Show less' : 'Show all'}</button>}
    </div>
  );
}

function PathText({ p, cls = 'arg', link }: { p: string; cls?: string; link?: boolean }) {
  const cwd = useContext(CwdCtx);
  const fileHref = useContext(FileHrefCtx);
  const shown = relPath(p, cwd);
  if (link && fileHref && p.startsWith('/')) return <a className={cls + ' fpath'} href={fileHref(p)} title={p}>{shown}</a>;
  return <span className={cls} title={p}>{shown}</span>;
}

const KIND: Record<string, string> = { created: 'new', modified: 'edit', deleted: 'deleted', moved: 'moved' };

function DiffFileView({ f, id }: { f: DiffFile; id: string }) {
  const cwd = useContext(CwdCtx);
  return (
    <div className="dfile">
      <div className="df-head">
        <span className={'df-kind ' + f.kind}>{KIND[f.kind] ?? f.kind}</span>
        <span className="df-path" title={f.path}>{f.from ? relPath(f.from, cwd) + ' → ' : ''}{relPath(f.path, cwd)}</span>
        <span className="df-stat"><span className="add">+{f.added}</span> <span className="del">−{f.removed}</span></span>
      </div>
      {!!f.lines?.length && (
        <Capped id={id} max={420}>
          <div className="dlines" role="table">
            {f.lines.map((l, i) => {
              const t = l[0], body = l.slice(1);
              if (t === '@') return <div key={i} className="dl hunk"><span className="g">⋯</span><span className="c">{body}</span></div>;
              return <div key={i} className={'dl ' + (t === '+' ? 'add' : t === '-' ? 'del' : 'ctx')}><span className="g">{t === '+' ? '+' : t === '-' ? '−' : ''}</span><span className="c">{body || ' '}</span></div>;
            })}
            {!!f.more && <div className="dl hunk"><span className="g">⋯</span><span className="c">{f.more} more lines</span></div>}
          </div>
        </Capped>
      )}
    </div>
  );
}

export function DiffView({ diff, id }: { diff: Diff; id: string }) {
  return (
    <div className="diff">
      {diff.truncated && <div className="note warn">Truncated: the machine cut this change short, so what is shown may be incomplete.</div>}
      {diff.files.map((f, i) => <DiffFileView key={i} f={f} id={id + ':' + i} />)}
      {!!diff.more && <div className="note">{diff.more} more files not shown</div>}
    </div>
  );
}

export function TodoList({ todos }: { todos: Todo[] }) {
  return (
    <ul className="todos">
      {todos.map((t, i) => (
        <li key={i} className={'td ' + t.status}>
          <span className="box" aria-hidden="true">{t.status === 'completed' ? '☑' : t.status === 'in_progress' ? '▣' : '☐'}</span>
          <span className="txt">{t.content}</span>
        </li>
      ))}
    </ul>
  );
}

export function KV({ args }: { args: Arg[] }) {
  return (
    <dl className="kv">
      {args.map((a, i) => <div key={i} className="kvr"><dt>{a.k}</dt><dd>{a.v}</dd></div>)}
    </dl>
  );
}

const stateOf = (c: ToolCall) => {
  const failed = c.result?.ok === false;
  return !c.result ? <span className="state">…</span> : failed ? <span className="state bad" aria-label="failed">✗</span> : c.result.ok ? <span className="state ok" aria-label="done">✓</span> : null;
};

/** A tool call the hub described (it has an op): icon, verb, argument, +N −M / 2/5, state; the body depends on the op. */
export function OpCall({ c }: { c: ToolCall }) {
  const u = c.use!;
  const op = u.op!;
  const [v] = callVerb(c);
  const failed = c.result?.ok === false;
  const key = 't:' + c.key;
  const files = u.diff?.files ?? [];
  const added = files.reduce((n, f) => n + f.added, 0);
  const removed = files.reduce((n, f) => n + f.removed, 0);
  const done = u.todos?.filter((t) => t.status === 'completed').length ?? 0;
  const pathArg = (op === 'read' || op === 'edit' || op === 'write') && (u.path || files[0]?.path);
  // an edit that worked says nothing the diff does not ("The file has been updated"); a failed one shows why
  const quiet = (op === 'edit' || op === 'write') && !!u.diff && c.result?.ok !== false;
  const arg = op === 'run' ? (u.summary || u.command || '') : u.summary ?? '';
  return (
    <Details k={key} className={'tool op-' + op + (failed ? ' failed' : '') + (op === 'other' && /^(Waited|Read output|Stopped shell)$/.test(u.label ?? '') ? ' quiet' : '')} defaultOpen={op === 'todo'}>
      {() => (
        <>
          <summary title={fmt(u.time ?? c.result?.time)}>
            <span className="ico">{opIcon(op)}</span><span className="t">{v}</span>
            {pathArg
              ? <PathText p={pathArg} link={op === 'read'} />
              : arg ? <span className={'arg' + (op === 'run' ? ' cmdline' : '')} title={arg}>{arg}</span> : <span className="arg" />}
            {files.length > 0 && <span className="stat"><span className="add">+{added}</span> <span className="del">−{removed}</span></span>}
            {op === 'todo' && !!u.todos?.length && <span className="stat plain">{done}/{u.todos.length}</span>}
            {u.truncated && !u.diff && <span className="stat plain" title="the machine cut this input short">truncated</span>}
            {stateOf(c)}
          </summary>
          <div className="tb">
            {op === 'run' && !!u.command && <pre className="cmd"><span className="prompt">$</span> {u.command}</pre>}
            {(op === 'edit' || op === 'write') && (u.diff ? <DiffView diff={u.diff} id={c.key} /> : (
              <>
                {!!pathArg && <div className="pathline"><PathText p={pathArg} /></div>}
                {!!u.args?.length && <KV args={u.args} />}
                {u.input && <Capped id={c.key + ':in'} max={200}><pre className="plain">{u.input}</pre></Capped>}
              </>
            ))}
            {op === 'todo' && (u.todos?.length ? <TodoList todos={u.todos} /> : u.input ? <Capped id={c.key + ':in'} max={200}><pre className="plain">{u.input}</pre></Capped> : null)}
            {(op === 'read' || op === 'search' || op === 'fetch' || op === 'agent' || op === 'other') && !!u.args?.length && <KV args={u.args} />}
            {op !== 'todo' && !quiet && c.result?.html && <Capped id={c.key + ':out'} max={240}><pre className="out" dangerouslySetInnerHTML={{ __html: c.result.html }} /></Capped>}
            {op !== 'todo' && !quiet && !c.result?.html && !!c.result?.text && <Capped id={c.key + ':out'} max={op === 'run' ? 240 : 200}><pre className={'plain result' + (failed ? ' bad' : '')}>{c.result.text}</pre></Capped>}
            {!u.diff && !u.args?.length && !u.command && !u.todos?.length && !c.result?.text && !c.result?.html && u.input && <Capped id={c.key + ':in'} max={200}><pre className="plain">{u.input}</pre></Capped>}
          </div>
        </>
      )}
    </Details>
  );
}
