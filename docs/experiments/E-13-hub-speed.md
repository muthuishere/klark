# E-13: hub speed from the browser

Date: 2026-12-29. Question: what makes the Go hub's web app slow, locally and over a ~150 ms link?

## Setup

The production build served by `klarkhub` on this Mac (M-series), an isolated data dir, two made-up machines over the real
link protocol (22 panes; the measured chat has 1000 rows), headless Chromium (chrome-agent), a TCP proxy adding 0 or
75 ms each way. One run each; bandwidth is not limited; the machine link is not delayed. Scripts:
[`experiments/hubperf/`](../../experiments/hubperf/).

## Numbers

| | local before | local after | +150 ms before | +150 ms after |
|---|---:|---:|---:|---:|
| first load: requests / transferred | 8 / 117 KB | 8 / 121 KB | 8 / 117 KB | 8 / 121 KB |
| JS gzipped (raw) | 95 (293) KB | 100 (306) KB | 95 (293) KB | 100 (306) KB |
| first contentful paint | 160 ms | 280 ms | 408 ms | 472 ms |
| sign-in to a usable list | 108 ms | 86 ms | 585 ms | 626 ms |
| open an agent, chat shown | 64 ms | 43 ms | 357 ms | 209 ms |
| bytes to open it (with trees) | 435 KB | 13 KB | 435 KB | 13 KB |
| back to an agent already opened | 28 ms | 9 ms | 203 ms | 23 ms |
| bytes to go back | 432 KB | 3 KB | 432 KB | 2 KB |
| send, message on screen | 694 ms | 16 ms | 738 ms | 59 ms |
| requests in 20 s, tab visible | 15 | 15 | 15 | 15 |
| requests in 20 s, tab hidden | 15 | 0 | 15 | 0 |

## Conclusion

Assets were already fine: text is gzipped and hashed files are `immutable`, so no change there (splitting the admin
pages out would save little; the paint and sign-in differences above are single-run noise). The causes were:

- opening a chat sent it twice, the second copy uncompressed in the event stream (`?after=<row id>` sends only new rows);
- nothing was kept when switching agents (the last 20 chats are now held in memory);
- a sent message appeared only after the machine's log was polled (it is now shown at once, marked "sending…");
- a hidden tab polled like a visible one.

## Follow-up

Not measured: a real remote hub, a bandwidth-limited link, a phone, the terminal view.
