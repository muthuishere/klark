# E-13: hub speed from the browser

Date: 2026-12-29. Question: what makes the Go hub's web app slow, locally and over a ~150 ms link?

## Setup

The production build served by `klarkhub` on an M-series Mac, an isolated data dir, two made-up machines over the real
link protocol (22 panes; the measured chat has 1000 rows), headless Chromium (chrome-agent), a TCP proxy adding 0 or
75 ms each way; bandwidth is not limited and the machine link is not delayed. Scripts:
[`experiments/hubperf/`](../../experiments/hubperf/). Runs alternated between the two builds on a busy machine (load
average about 18): times are medians of 3 runs (before) and 2 (after), good to a few tens of ms. Byte and request
counts repeat exactly.

## Numbers

| | local before | local after | +150 ms before | +150 ms after |
|---|---:|---:|---:|---:|
| first load: requests / transferred | 8 / 117 KB | 8 / 122 KB | 8 / 117 KB | 8 / 122 KB |
| JS gzipped (raw) | 95 (293) KB | 100 (306) KB | 95 (293) KB | 100 (306) KB |
| first contentful paint | 272 ms | 166 ms | 488 ms | 526 ms |
| sign-in to a usable list | 255 ms | 77 ms | 550 ms | 534 ms |
| open an agent, chat shown | 114 ms | 45 ms | 213 ms | 202 ms |
| bytes to open it (with trees) | 435 KB | 13 KB | 435 KB | 13 KB |
| open a second agent | 51 ms | 34 ms | 187 ms | 188 ms |
| back to an agent already opened | 32 ms | 10 ms | 182 ms | 29 ms |
| bytes to go back | 432 KB | 3 KB | 432 KB | 3 KB |
| send, message on screen | 626 ms | 12 ms | 838 ms | 38 ms |
| requests in 20 s, tab visible | 15 | 15 | 15 | 15 |
| requests in 20 s, tab hidden | 15 | 0 | 15 | 0 |

With the proxy cutting every connection held 60 s (`CUT=1`), over 135 s on an open chat: before, the stream reopened
twice and the whole chat was fetched again (957 KB down); after, it reopened with `after=` (98 KB down, mostly tree
polling), and a message sent afterwards appeared once.

## Conclusion

Assets were already fine: text is gzipped and hashed files are `immutable`, so no change there. Paint, sign-in and the
first open of an agent are unchanged within the noise. The causes of the real gaps were:

- opening a chat sent it twice, the second copy uncompressed in the event stream (`?after=<row id>` sends only new rows);
- nothing was kept when switching agents (the last 20 chats are now held in memory);
- a sent message appeared only after the machine's log was polled (it is now shown at once, marked "sending…"; the
  round trip itself is unchanged);
- a hidden tab polled like a visible one.

## Follow-up

Not measured: a real remote hub, a bandwidth-limited link, a phone, the terminal view.
