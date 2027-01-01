package chat

import (
	"fmt"
	"strings"
	"testing"
)

func TestAgyLoneModelFooterIsDropped(t *testing.T) {
	got := fmt.Sprint(Transform("agy", "> hello\n\n                  auto · Gemini Neon · medium\n"))
	if strings.Contains(got, "Gemini Neon") || !strings.Contains(got, "hello") {
		t.Fatalf("got %q", got)
	}
	if got := fmt.Sprint(Transform("agy", "Use Gemini Neon · medium effort for this\n")); !strings.Contains(got, "medium effort") {
		t.Fatalf("a reply about the model was dropped: %q", got)
	}
}
