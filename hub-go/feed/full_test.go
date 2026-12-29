package feed

import (
	"fmt"
	"testing"

	"github.com/muthuishere/klark/hub-go/chat"
)

// A chat at MaxItems drops its oldest rows, so its length stops changing: new rows must still be kept and streamed.
func TestFullChatStillGrows(t *testing.T) {
	rows := func(from, n int) (out []chat.Item) {
		for i := from; i < from+n; i++ {
			out = append(out, chat.Item{ID: fmt.Sprint(i)})
		}
		return out
	}
	f := &Feed{}
	f.applyTranscript(rows(0, MaxItems), "a")
	var s Sent
	s.Next(f.st)

	f.applyTranscript(rows(MaxItems, 3), "b")
	if got := f.st.Rows[len(f.st.Rows)-1].ID; len(f.st.Rows) != MaxItems || got != fmt.Sprint(MaxItems+2) {
		t.Fatalf("kept %d rows, last %s", len(f.st.Rows), got)
	}
	ev, ok := s.Next(f.st)
	if !ok || ev.Replace || len(ev.Rows) != 3 || ev.Rows[0].ID != fmt.Sprint(MaxItems) {
		t.Fatalf("stream: ok=%v replace=%v rows=%d", ok, ev.Replace, len(ev.Rows))
	}

	// More new rows than the chat holds: nothing sent before is left, so the whole chat goes out.
	f.applyTranscript(rows(2*MaxItems, MaxItems+5), "c")
	if ev, ok = s.Next(f.st); !ok || !ev.Replace || len(ev.Rows) != MaxItems {
		t.Fatalf("overrun: ok=%v replace=%v rows=%d", ok, ev.Replace, len(ev.Rows))
	}
}
