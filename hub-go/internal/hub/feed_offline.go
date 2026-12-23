package hub

import "encoding/json"

// ChatFromTranscript renders a get_transcript result (what "klark transcript --json" prints) into the ChatState
// the hub serves for GET .../chat, through the same Feed.apply path, with no machine or database. It backs the
// offline preview tool (cmd/chatdump).
func ChatFromTranscript(machine, pane string, raw json.RawMessage) ChatState {
	f := (&Runtime{}).Feed(machine, pane)
	f.apply(raw)
	return f.State()
}
