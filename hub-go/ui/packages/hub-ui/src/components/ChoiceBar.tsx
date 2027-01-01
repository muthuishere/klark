import { useEffect, useRef, useState } from 'react';
import type { Blocked, Choice } from '../types';

/** Keys that pick (or, in a multi select, toggle) `key`. A direct menu takes the digit. Else, from the highlighted
 * option, up/down then enter (space to toggle); without a known highlight, the digit itself. */
export function choiceKeys(b: Blocked, key: string): string[] {
  const keys = (b.choices ?? []).map((c) => c.key);
  const to = keys.indexOf(key);
  const from = b.selected ? keys.indexOf(b.selected) : -1;
  if (to < 0) return [];
  const exact = b.choices?.[to].keys;
  if (exact?.length) return exact;
  if (b.direct && Number(key) <= 9) return [key];
  if (from < 0) return [key];
  const d = to - from;
  return [...Array(Math.abs(d)).fill(d > 0 ? 'down' : 'up'), b.multi ? 'space' : 'enter'];
}

/** Keys that submit a multi select. Enter on the write-in row would open its field, so step off it first. */
function submitKeys(b: Blocked): string[] {
  if (b.nextKey) return [b.nextKey];
  return b.choices?.some((c) => c.writeIn && c.key === b.selected) ? ['up', 'enter'] : ['enter'];
}

const UNLOCK_MS = 1500;
const TYPE_DELAY_MS = 250;

export interface ChoiceBarProps {
  blocked: Blocked;
  onKeys: (keys: string[]) => Promise<unknown> | void;
  /** Types text into the pane, for a write-in. Without it the write-in is a plain option. Rejects when not sent. */
  onText?: (text: string) => Promise<unknown>;
}

/** The agent's choice menu as buttons under the last message. */
export function ChoiceBar({ blocked, onKeys, onText }: ChoiceBarProps) {
  const sig = JSON.stringify(blocked);
  const [sending, setSending] = useState(false);
  const [locked, setLocked] = useState<string | null>(null); // the state a key was pressed on
  const [ticks, setTicks] = useState<Record<string, boolean>>({});
  const [text, setText] = useState('');
  const inFlight = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout>>();
  useEffect(() => { setLocked(null); setTicks({}); }, [sig]);
  useEffect(() => { setText(''); }, [blocked.step, blocked.question]);
  useEffect(() => () => clearTimeout(timer.current), []);

  const choices = blocked.choices ?? [];
  if (!choices.length) return null;
  const disabled = sending || locked === sig;
  const { multi, writing } = blocked;
  const nav = blocked.nav ?? [];
  const [at, of] = (blocked.step ?? '').split('/');

  const run = async (action: () => Promise<unknown>) => {
    if (inFlight.current || locked === sig) return;
    inFlight.current = true;
    setSending(true);
    clearTimeout(timer.current);
    try {
      await action();
      setLocked(sig);
      timer.current = setTimeout(() => { setLocked(null); setTicks({}); }, UNLOCK_MS);
    } catch {
      setTicks({}); // not sent: the host says so
    } finally {
      inFlight.current = false;
      setSending(false);
    }
  };
  const press = (keys: string[]) => { if (keys.length) void run(async () => onKeys(keys)); };
  const checked = (c: Choice) => ticks[c.key] ?? !!c.checked;
  const pick = (c: Choice) => {
    if (inFlight.current || locked === sig) return;
    if (multi && !c.writeIn) setTicks((t) => ({ ...t, [c.key]: !checked(c) }));
    press(choiceKeys(blocked, c.key));
  };
  const write = (c: Choice) => {
    const value = text.trim();
    if (!value || !onText) return;
    void run(async () => {
      if (!writing) {
        await onKeys(choiceKeys(blocked, c.key));
        await new Promise((r) => setTimeout(r, TYPE_DELAY_MS));
      }
      if (blocked.direct) await onKeys(['ctrl+u']); // agy reopens the field with the earlier answer in it
      await onText(value);
      await onKeys(['enter']);
      setText('');
    });
  };

  const short = !blocked.step && !multi && !nav.includes('back') && choices.length <= 3 && choices.every((c) => c.label.length <= 24 && !c.writeIn);
  const badge = (c: Choice) => c.recommended && <span className="badge">Recommended</span>;
  const option = (c: Choice) => {
    if (c.writeIn && onText) {
      const given = c.checked ? c.label : '';
      return (
        <form key={c.key} className="writein" onSubmit={(e) => { e.preventDefault(); write(c); }}>
          <span className="opt-n">{c.key}</span>
          <input type="text" aria-label="Write your answer" placeholder={given ? `Your answer: ${given}` : 'Write your own answer'}
            value={text} onChange={(e) => setText(e.target.value)} />
          <button type="submit" disabled={disabled || !text.trim()}>Send</button>
        </form>
      );
    }
    const on = checked(c);
    return (
      <button type="button" key={c.key} role={multi ? 'checkbox' : 'radio'} aria-checked={on} disabled={disabled || writing}
        className={'opt' + (c.key === blocked.selected ? ' chosen' : '')} onClick={() => pick(c)}>
        <span className="opt-n">{c.key}</span><span className="mark" aria-hidden="true" />
        <span className="opt-label">{c.label}{badge(c)}</span>
      </button>
    );
  };
  const skip = <button type="button" className="ghost" disabled={disabled} onClick={() => press(['esc'])}>{blocked.direct ? 'Skip' : 'Esc'}</button>;

  return (
    <div className="blocked chat-col" role="group" aria-label="Agent is waiting for your answer">
      <div className="blocked-head">
        <span className="blocked-label">Waiting for you</span>
        {of && <span className="blocked-step">Question {at} of {of}</span>}
      </div>
      {blocked.question && <div className="blocked-q">{blocked.question}</div>}
      {short ? (
        <div className="quick">
          {choices.map((c) => (
            <button type="button" key={c.key} disabled={disabled} className={c.key === blocked.selected ? 'chosen' : undefined}
              onClick={() => pick(c)}>{c.key}. {c.label}{badge(c)}</button>
          ))}
          {skip}
        </div>
      ) : (
        <>
          <div className="opts" role={multi ? 'group' : 'radiogroup'} aria-label="Options">{choices.map(option)}</div>
          <div className="quick">
            {/* With the write-in field open, esc goes back to the menu. */}
            {nav.includes('back') && <button type="button" className="ghost" disabled={disabled} onClick={() => press([writing ? 'esc' : 'left'])}>Back</button>}
            {multi && !writing && <button type="button" className="primary" disabled={disabled} onClick={() => press(submitKeys(blocked))}>{nav.includes('next') ? 'Next' : 'Submit'}</button>}
            {!multi && !writing && nav.includes('next') && <button type="button" className="ghost" disabled={disabled} onClick={() => press(['right'])}>Next</button>}
            {!writing && (!blocked.direct || nav.includes('skip')) && skip}
          </div>
        </>
      )}
    </div>
  );
}
