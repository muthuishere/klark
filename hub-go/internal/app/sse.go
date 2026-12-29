package app

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
	"time"

	"github.com/muthuishere/klark/hub-go/feed"
	"github.com/muthuishere/klark/hub-go/internal/hub"
)

// sessionRecheck bounds how long a stream outlives a sign-in ended by another process
// (`klarkhub reset-password`); inside this process Revoked() is immediate.
var sessionRecheck = 5 * time.Second

type sse struct {
	w  http.ResponseWriter
	rc *http.ResponseController
}

func newSSE(w http.ResponseWriter) *sse {
	h := w.Header()
	h.Set("Content-Type", "text/event-stream")
	h.Set("Cache-Control", "no-cache, no-transform")
	h.Set("X-Accel-Buffering", "no")
	h.Set("Connection", "keep-alive")
	w.WriteHeader(http.StatusOK)
	s := &sse{w: w, rc: http.NewResponseController(w)}
	_ = s.rc.Flush()
	return s
}

// event writes one SSE event; data is a string (sent as is) or anything JSON.
func (s *sse) event(name string, data any) error {
	var d string
	switch v := data.(type) {
	case string:
		d = v
	default:
		b, _ := json.Marshal(v)
		d = string(b)
	}
	if _, err := fmt.Fprintf(s.w, "event: %s\ndata: %s\n\n", name, strings.ReplaceAll(d, "\n", "\ndata: ")); err != nil {
		return err
	}
	return s.rc.Flush()
}

func (s *sse) ping() error {
	if _, err := fmt.Fprint(s.w, ": ping\n\n"); err != nil {
		return err
	}
	return s.rc.Flush()
}

type treeEvent struct {
	Rev      string          `json:"rev"`
	Snapshot json.RawMessage `json:"snapshot"`
}

// machineEvents streams a machine's `tree` (when its revision changes) and `status` ({online}) events. The hub
// asks the machine for its tree only while this stream, or another watcher, is open.
func (a *App) machineEvents(w http.ResponseWriter, r *http.Request) {
	id, ok := a.machineOr404(w, r)
	if !ok {
		return
	}
	tw := a.Runtime.WatchTree(id)
	defer tw.Close()
	revoked := a.Auth.Revoked()
	recheck := time.NewTicker(sessionRecheck)
	defer recheck.Stop()
	s := newSSE(w)
	_ = s.event("status", map[string]bool{"online": a.Runtime.Online(id)})
	keep := time.NewTicker(15 * time.Second)
	defer keep.Stop()
	for {
		select {
		case <-r.Context().Done():
			return
		case <-recheck.C:
			if _, ok := a.Auth.Current(r); !ok {
				return
			}
		case <-revoked: // a password or username changed: is this stream's sign-in still good?
			revoked = a.Auth.Revoked()
			if _, ok := a.Auth.Current(r); !ok {
				return
			}
		case ev := <-tw.C:
			if ev.Online != nil {
				_ = s.event("status", map[string]bool{"online": *ev.Online})
			}
			if ev.Tree != nil {
				if s.event("tree", treeEvent{ev.Tree.Rev, ev.Tree.Snapshot}) != nil {
					return
				}
			}
		case <-keep.C:
			if s.ping() != nil {
				return
			}
		}
	}
}

// paneEvents is the pane's live stream. Always: `chat` ({rows}, upserted by id), `tree` and `status`. With
// ?after=<row id> the first `chat` carries only the rows after it (jsonl chats; else the whole chat). With
// ?frames=1 also `frame` ({data: base64 bytes, reset?: true to clear and repaint}) and `size` ({cols,rows}),
// and `closed` ({reason}); only then does the machine stream the pane.
func (a *App) paneEvents(w http.ResponseWriter, r *http.Request) {
	id, ok := a.machineOr404(w, r)
	if !ok {
		return
	}
	pane := r.PathValue("pane")
	wantFrames := r.URL.Query().Get("frames") == "1"

	var frames <-chan hub.Event
	if wantFrames {
		v, err := a.Runtime.Watch(id, pane)
		if err != nil {
			failure(w, err)
			return
		}
		frames = v.C
		defer v.Close()
	}
	pf := a.Runtime.Feed(id, pane)
	fw := pf.Watch()
	defer fw.Close()
	tw := a.Runtime.WatchTree(id)
	defer tw.Close()

	if pf.State().Rev == 0 && a.Runtime.Online(id) { // a first paint with the chat, not an empty one
		ctx, cancel := context.WithTimeout(r.Context(), 8*time.Second)
		pf.PollOnce(ctx)
		cancel()
	}
	revoked := a.Auth.Revoked()
	recheck := time.NewTicker(sessionRecheck)
	defer recheck.Stop()
	s := newSSE(w)
	_ = s.event("status", map[string]bool{"online": a.Runtime.Online(id)})
	repaint := func() {
		ctx, cancel := context.WithTimeout(r.Context(), 8*time.Second)
		defer cancel()
		if screen, err := a.Runtime.ReadScreen(ctx, id, pane); err == nil {
			_ = s.event("frame", map[string]any{"data": encodeB64(screen), "reset": true})
		}
	}
	if wantFrames {
		repaint()
	}
	sent := feed.Sent{} // rows upserted by id; replace only when the chat is not an append-only jsonl one
	// A viewer that already holds rows (?after=<last row id>) gets only what is newer.
	sent.Resume(pf.State(), r.URL.Query().Get("after"))
	sendChat := func() bool {
		ev, ok := sent.Next(pf.State())
		return !ok || s.event("chat", ev) == nil
	}
	if !sendChat() {
		return
	}
	keep := time.NewTicker(15 * time.Second)
	defer keep.Stop()
	for {
		select {
		case <-r.Context().Done():
			return
		case <-recheck.C:
			if _, ok := a.Auth.Current(r); !ok {
				return
			}
		case <-revoked:
			revoked = a.Auth.Revoked()
			if _, ok := a.Auth.Current(r); !ok {
				return
			}
		case <-fw.C:
			if !sendChat() {
				return
			}
		case ev := <-tw.C:
			if ev.Online != nil {
				_ = s.event("status", map[string]bool{"online": *ev.Online})
			}
			if ev.Tree != nil {
				_ = s.event("tree", treeEvent{ev.Tree.Rev, ev.Tree.Snapshot})
			}
		case ev := <-frames:
			var err error
			switch ev.Type {
			case "frame":
				err = s.event("frame", map[string]any{"data": ev.Data})
			case "size":
				err = s.event("size", map[string]int{"cols": ev.Cols, "rows": ev.Rows})
			case "closed":
				err = s.event("closed", map[string]string{"reason": ev.Data})
			case "resync":
				repaint()
			}
			if err != nil {
				return
			}
		case <-keep.C:
			if s.ping() != nil {
				return
			}
		}
	}
}
