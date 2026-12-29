import { useEffect, useState, type FormEvent } from 'react';
import { useAuth } from '../auth';
import { api } from '../lib/api';
import { PageBar } from '../shell';
import type { Account } from '../lib/types';
import { Notice } from './Admin';

/** /settings/account: the signed-in person's own username, display name and password. */
export function AccountSettings() {
  const { me, setMe } = useAuth();
  const [acc, setAcc] = useState<Account | null>(null);
  const [username, setUsername] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [current, setCurrent] = useState('');
  const [next, setNext] = useState('');
  const [again, setAgain] = useState('');
  const [ok, setOk] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const show = (a: Account) => { setAcc(a); setUsername(a.username); setDisplayName(a.displayName); };
  useEffect(() => { api<Account>('api/account').then(show).catch((e) => setErr((e as Error).message)); }, []);

  const min = acc?.minPassword ?? 8;
  const renaming = !!acc && username.trim() !== acc.username;
  const needsCurrent = renaming || next !== '';

  const save = async (e: FormEvent) => {
    e.preventDefault();
    setOk(null); setErr(null);
    if (next !== again) { setErr('The two new passwords are not the same.'); return; }
    if (next && next.length < min) { setErr(`The new password must be at least ${min} characters.`); return; }
    if (needsCurrent && !current) { setErr('Enter your current password.'); return; }
    setBusy(true);
    try {
      const saved = await api<Account>('api/account', { method: 'PUT', json: { username: username.trim(), displayName: displayName.trim(), currentPassword: current, newPassword: next } });
      show(saved);
      setCurrent(''); setNext(''); setAgain('');
      setMe({ ...me, username: saved.username, displayName: saved.displayName });
      setOk(next ? 'Saved. Other sign-ins of this account have ended.' : 'Saved.');
    } catch (x) {
      setErr((x as Error).message);
    } finally { setBusy(false); }
  };

  return (
    <main className="pane-app">
      <PageBar title="Account" />
      <div className="page admin">
        <h1>Account</h1>
        {!acc && <Notice ok={null} err={err} />}
        {!acc && !err && <p className="muted" role="status">Loading…</p>}
        {acc && !acc.editable && (
          <>
            <p>Username: <b>{acc.username}</b></p>
            <p>Display name: {acc.displayName}</p>
            <p className="muted">This account is managed by {acc.managedBy}. Change it there.</p>
          </>
        )}
        {acc?.editable && (
          <form className="stack account" onSubmit={save} noValidate>
            <label>Username<input name="username" autoComplete="username" autoCapitalize="none" spellCheck={false} required readOnly={!!acc.usernameFixed} value={username} onChange={(e) => setUsername(e.target.value)} /></label>
            {acc.usernameFixed && <p className="muted">{acc.usernameFixed[0].toUpperCase() + acc.usernameFixed.slice(1)}.</p>}
            <label>Display name<input name="name" autoComplete="name" value={displayName} onChange={(e) => setDisplayName(e.target.value)} /></label>
            {acc.passwordVar ? (
              <p className="muted">The password is set by <code>{acc.passwordVar}</code> on every start of the hub. Change it there.</p>
            ) : (
              <>
                <label>New password<input name="new-password" type="password" autoComplete="new-password" value={next} onChange={(e) => setNext(e.target.value)} /></label>
                <label>New password again<input name="new-password-again" type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} /></label>
              </>
            )}
            <label>Current password<input name="current-password" type="password" autoComplete="current-password" value={current} onChange={(e) => setCurrent(e.target.value)} /></label>
            <p className="muted">Needed to change the username or the password.</p>
            <Notice ok={ok} err={err} />
            <button type="submit" disabled={busy}>{busy ? 'Saving…' : 'Save'}</button>
          </form>
        )}
      </div>
    </main>
  );
}
