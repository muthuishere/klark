import { memo, useContext, type ReactNode } from 'react';
import { askAnswers, diffTotals, groupPhrase, pairCalls, phrase, toolIcon, verb, type ChatRowModel, type ToolCall } from '../chat';
import { CwdCtx, Details, FileHrefCtx, OpenCtx } from './ctx';
import { OpCall } from './toolviews';

export { CwdCtx, FileHrefCtx, OpenCtx };

const fmt = (t?: string) => (t ? new Date(t).toLocaleString() : undefined);

function Html({ html, cls }: { html?: string; cls: string }) {
  // The hub renders markdown / ANSI to escaped HTML on the server (Markdig-equivalent pipeline); nothing here is user-supplied raw HTML.
  return <div className={cls} dangerouslySetInnerHTML={{ __html: html ?? '' }} />;
}

function Call({ c }: { c: ToolCall }) {
  const fileHref = useContext(FileHrefCtx);
  if (c.kind === 'thinking') {
    const first = (c.use?.text ?? '').split('\n').find((l) => l.trim()) ?? '';
    return (
      <Details k={'t:' + c.key} className="tool think">
        {() => (<><summary><span className="ico">✦</span><span className="t">Thought</span><span className="arg">{first.replace(/^\*+|\*+$/g, '')}</span></summary><pre className="tool-body">{c.use?.text}</pre></>)}
      </Details>
    );
  }
  if (c.use?.op) return <OpCall c={c} />;
  const name = c.use?.tool ?? c.result?.tool ?? 'Tool';
  // A result whose call was not loaded (the call is on an earlier page) has no name: show its first line, quietly.
  const orphan = !c.use && !c.result?.tool;
  const arg = c.use?.summary ?? (orphan ? (c.result?.text ?? '').split('\n').find((l) => l.trim())?.slice(0, 120) ?? '' : '');
  const [v, noun] = orphan ? ['Result', ''] : verb(name);
  const isFile = noun === 'file' && arg.startsWith('/') && !!fileHref;
  const failed = c.result?.ok === false;
  return (
    <Details k={'t:' + c.key} className={'tool' + (failed ? ' failed' : '') + (orphan ? ' quiet' : '')}>
      {() => (
        <>
          <summary title={fmt(c.use?.time ?? c.result?.time)}>
            <span className="ico">{toolIcon(name)}</span><span className="t">{v}</span>
            {arg && (isFile
              ? <a className="arg fpath" href={fileHref!(arg)}>{arg}</a>
              : <span className="arg">{arg}</span>)}
            {!c.result ? <span className="state">…</span> : failed ? <span className="state bad" aria-label="failed">✗</span> : c.result.ok ? <span className="state ok" aria-label="done">✓</span> : null}
          </summary>
          {c.use?.input && <pre className="tool-body">{c.use.input}</pre>}
          {c.result?.text && <pre className="tool-body result">{c.result.text}</pre>}
        </>
      )}
    </Details>
  );
}

function Body({ item }: { item: { html?: string; text?: string; kind: string } }) {
  if (item.kind === 'output') return <pre className="out" dangerouslySetInnerHTML={{ __html: item.html ?? '' }} />;
  return item.html != null ? <Html html={item.html} cls="md" /> : <div className="md"><p>{item.text}</p></div>;
}

function Ask({ row }: { row: ChatRowModel }) {
  const [use, result] = row.items;
  const questions = use.questions ?? [];
  const text = result ? result.text ?? stripTags(result.html) : '';
  const answers = result ? askAnswers(questions.map((q) => q.question), text) : null;
  const raw = result && !answers ? text.trim() : '';
  return (
    <div className="ask" data-id={row.key} title={fmt(use.time)}>
      {questions.map((q, i) => (
        <div key={i} className="ask-item">
          <div className="ask-q">{q.question}</div>
          {answers?.[i] ? <div className="ask-a">{answers[i]}</div>
            : !raw && <div className="ask-none">{result ? 'Skipped' : 'Waiting for your answer'}</div>}
        </div>
      ))}
      {raw && <pre className="ask-raw">{raw}</pre>}
    </div>
  );
}

function ChatRowImpl({ row }: { row: ChatRowModel }) {
  const first = row.items[0];
  switch (row.kind) {
    case 'ask':
      return <Ask row={row} />;
    case 'user':
      return <div className={'msg user' + (first.pending ? ' pending' : '')} data-id={row.key} title={fmt(first.time)}><div className={'bubble' + (first.op === 'slash' ? ' slash' : '')}>{first.text ?? stripTags(first.html)}</div>{first.pending && <span className="sending" role="status">{first.pending === 'late' ? 'sent, not in the chat yet' : 'sending…'}</span>}</div>;
    case 'text':
      return <div className="msg asst" data-id={row.key} title={fmt(first.time)}><Body item={first} /></div>;
    case 'block': {
      const cmd = row.items.find((i) => i.kind === 'command');
      const out = row.items.find((i) => i.kind === 'output');
      const lines = out?.lines ?? (out?.html ? out.html.split('\n').length : 0);
      return (
        <Details k={'b:' + row.key} className="block" defaultOpen={lines <= 40}>
          {() => (
            <>
              <summary><span className="prompt">$</span><span className="cmd">{cmd?.text ?? 'output'}</span>{lines > 0 && <span className="state">{lines} {lines === 1 ? 'line' : 'lines'}</span>}</summary>
              {out && <Body item={out} />}
            </>
          )}
        </Details>
      );
    }
    default: {
      const calls = pairCalls(row.items);
      if (calls.length === 1) return <div data-id={row.key}><Call c={calls[0]} /></div>;
      const tools = calls.filter((c) => c.kind === 'tool');
      const label = tools.some((c) => c.use?.op) ? groupPhrase(calls) : phrase(tools.map((c) => c.use?.tool ?? c.result?.tool ?? 'Tool'), calls.length - tools.length);
      const dt = diffTotals(calls);
      const bad = tools.some((c) => c.result?.ok === false);
      const pending = tools.some((c) => !c.result);
      const ok = tools.length > 0 && tools.every((c) => c.result?.ok === true);
      return (
        <Details k={'g:' + row.key} className="tools">
          {() => (
            <>
              <summary><span className="ico">⋯</span><span className="t">{label}</span>{(dt.added > 0 || dt.removed > 0) && <span className="stat"><span className="add">+{dt.added}</span> <span className="del">−{dt.removed}</span></span>}{bad ? <span className="state bad" aria-label="failed">✗</span> : pending ? <span className="state">…</span> : ok ? <span className="state ok" aria-label="done">✓</span> : null}</summary>
              <div className="tool-list">{calls.map((c) => <Call key={c.key} c={c} />)}</div>
            </>
          )}
        </Details>
      );
    }
  }
}

export function stripTags(html?: string): string {
  return (html ?? '').replace(/<[^>]*>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&');
}

/** A row re-renders only when its content (stamp) changes. */
export const ChatRow = memo(ChatRowImpl, (a, b) => a.row.stamp === b.row.stamp && a.row.kind === b.row.kind);
