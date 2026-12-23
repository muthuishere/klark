package chat

import (
	"html"
	"strings"
)

// CodeBlockHTML is a fenced code block as the UI draws it: a header with the language and a copy button, then the
// highlighted code (hljs-* classes; unknown languages stay plain). The copy button is wired by the chat view.
func CodeBlockHTML(code, lang string) string {
	label := strings.TrimSpace(lang)
	if i := strings.IndexAny(label, " {\t"); i > 0 {
		label = label[:i]
	}
	hl := HighlightLang(label)
	cls := "hljs"
	if label != "" {
		cls += " language-" + html.EscapeString(label)
	}
	return "<div class=\"codeblk\"><div class=\"code-head\"><span>" + html.EscapeString(label) +
		"</span><button type=\"button\" class=\"copy\">Copy</button></div><pre><code class=\"" + cls + "\" data-lang=\"" +
		html.EscapeString(hl) + "\">" + Highlight(code, label) + "</code></pre></div>\n"
}
