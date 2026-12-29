package feed

import (
	"testing"

	"github.com/muthuishere/klark/hub-go/chat"
)

func TestResume(t *testing.T) {
	st := ChatState{Source: "jsonl", Rev: 4, Rows: []chat.Item{{ID: "a"}, {ID: "b"}, {ID: "c"}}}

	var s Sent
	if !s.Resume(st, "b") {
		t.Fatal("a known row must resume")
	}
	ev, ok := s.Next(st)
	if !ok || ev.Replace || len(ev.Rows) != 1 || ev.Rows[0].ID != "c" {
		t.Fatalf("delta: %v %+v", ok, ev)
	}

	var cur Sent
	cur.Resume(st, "c")
	if ev, ok := cur.Next(st); !ok || ev.Replace || ev.Rows == nil || len(ev.Rows) != 0 {
		t.Fatalf("up to date: %v %+v", ok, ev)
	}

	for name, c := range map[string]struct {
		st    ChatState
		after string
	}{
		"unknown row": {st, "zz"},
		"no id":       {st, ""},
		"screen chat": {ChatState{Source: "screen", Rev: 1, Rows: st.Rows}, "b"},
	} {
		var x Sent
		if x.Resume(c.st, c.after) {
			t.Fatalf("%s resumed", name)
		}
		if ev, ok := x.Next(c.st); !ok || !ev.Replace || len(ev.Rows) != 3 {
			t.Fatalf("%s: %+v", name, ev)
		}
	}
}
