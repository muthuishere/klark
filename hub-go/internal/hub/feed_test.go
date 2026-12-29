package hub

import (
	"encoding/json"
	"fmt"
	"testing"

	"github.com/muthuishere/klark/hub-go/chat"
	"github.com/muthuishere/klark/hub-go/internal/hubchat"
)

// A chat at MaxItems drops its oldest rows, so its length stops changing: new rows must still be kept.
func TestFullChatStillGrows(t *testing.T) {
	page := func(from, n int, cursor string) json.RawMessage {
		items := []map[string]any{}
		for i := from; i < from+n; i++ {
			items = append(items, map[string]any{"id": fmt.Sprint("r", i), "role": "assistant", "kind": "text", "text": "x"})
		}
		raw, err := json.Marshal(map[string]any{"source": "jsonl", "agent": "claude", "cursor": cursor, "items": items})
		if err != nil {
			t.Fatal(err)
		}
		return raw
	}
	f := (&Runtime{}).Feed("m", "w1:p1")
	f.apply(page(0, hubchat.MaxItems, "a"))
	before := f.version
	f.apply(page(hubchat.MaxItems, 2, "b"))
	var rows []chat.Item = f.items
	if want := fmt.Sprint("r", hubchat.MaxItems+1); f.version == before || len(rows) != hubchat.MaxItems || rows[len(rows)-1].ID != want {
		t.Fatalf("version %d -> %d, %d rows, last %s", before, f.version, len(rows), rows[len(rows)-1].ID)
	}
}
