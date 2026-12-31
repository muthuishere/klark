import { describe, expect, it } from 'vitest';
import { agentIcon, agentKey, displayName } from '../src/panes';
import { readerClass } from '../src/components/HubPane';

describe('agentKey', () => {
  it('knows every agent the hub reads from its own log', () => {
    expect(agentKey('claude')).toBe('claude');
    expect(agentKey('devin')).toBe('devin');
    expect(agentKey('codex')).toBe('codex');
    expect(agentKey('opencode')).toBe('opencode');
    expect(agentIcon('opencode')).toBe('◇');
  });
  it('shows an agy conversation by its own name', () => {
    const name = (title: string) => displayName({ pane_id: 'w1:p1', agent: 'agy', cwd: '/w/app', title });
    expect(name('⚑ 1 needs you · Antigravity CLI · Pick a storage')).toBe('Pick a storage');
    expect(name('Antigravity CLI')).toBe('agy · app');
    expect(name('⚑ 2 need you')).toBe('agy · app');
  });
  it('knows Antigravity (agy) by either name, with its own icon and a proportional, non-generic reader', () => {
    expect(agentKey('agy')).toBe('agy');
    expect(agentKey('Antigravity')).toBe('agy');
    expect(agentKey('antigravity')).toBe('agy');
    expect(agentIcon('agy')).toBe('✦');
    expect(readerClass('agy')).toBe('agy');
    expect(readerClass('antigravity')).toBe('agy');
    expect(readerClass('agy')).not.toBe('generic');
    expect(readerClass('grok')).toBe('generic');
    expect(readerClass('')).toBe('shell');
  });
  it('falls back for agents read from the screen, and a plain shell', () => {
    expect(agentKey('grok')).toBe('other');
    expect(agentKey('strategy-bot')).toBe('other'); // "agy" only as a word
    expect(agentKey('')).toBe('shell');
  });
});

describe('karya', () => {
  it('has its own badge, chat style and pane name', () => {
    expect(agentKey('karya')).toBe('karya');
    expect(agentKey('karyas')).toBe('other');
    expect(readerClass('karya')).toBe('karya');
    for (const title of ['Karya · Fix the build · app', '? Karya · Fix the build · app']) {
      expect(displayName({ pane_id: 'w1:p1', agent: 'karya', cwd: '/work/app', terminal_title_stripped: title })).toBe('Fix the build · app');
    }
  });
});
