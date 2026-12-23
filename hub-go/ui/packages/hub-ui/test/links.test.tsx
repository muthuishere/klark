import { fireEvent, render, screen } from '@testing-library/react';
import { ChatView } from '../src';

describe('chat links', () => {
  it('an external link without a target opens in a new tab; an in-app file link goes to onNavigate', () => {
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    const nav = vi.fn(() => true);
    render(<ChatView items={[{ id: '1', role: 'assistant', kind: 'text', html: '<p><a href="https://example.com/x">out</a> <a class="fpath" href="/m/a/f?path=/x.go">file</a> <a target="_blank" href="https://example.com/y">tab</a></p>' }]} onNavigate={nav} />);
    fireEvent.click(screen.getByText('out'));
    expect(open).toHaveBeenCalledWith('https://example.com/x', '_blank', 'noopener,noreferrer');
    fireEvent.click(screen.getByText('file'));
    expect(nav).toHaveBeenCalledTimes(1);
    expect(open).toHaveBeenCalledTimes(1);
    open.mockRestore();
  });
});
