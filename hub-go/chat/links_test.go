package chat

import (
	"strings"
	"testing"
)

func TestExternalLinksOpenInNewTab(t *testing.T) {
	segs := RenderMarkdown("see [docs](https://example.com/a?b=1) and http://example.org/x and [file](/m/x/f?path=/a) and [mail](mailto:a@b.c)", false)
	h := SegmentsHTML(segs)
	if n := strings.Count(h, `target="_blank" rel="noopener noreferrer"`); n != 2 {
		t.Fatalf("want 2 external anchors with target, got %d in %s", n, h)
	}
	if strings.Contains(h, `href="/m/x/f?path=/a" target`) {
		t.Fatalf("in-app link must not get a target: %s", h)
	}
	again := ExternalLinks(h)
	if again != h {
		t.Fatalf("not idempotent: %s", again)
	}
}
