package chat

import "regexp"

var externalA = regexp.MustCompile(`<a ([^>]*?href="https?://[^">]*"[^>]*)>`)

// ExternalLinks makes every http(s) link open in a new tab (target=_blank, rel=noopener noreferrer) so following one never
// replaces the chat. Links that already have a target are left alone; in-app links (relative hrefs) are untouched.
func ExternalLinks(html string) string {
	return externalA.ReplaceAllStringFunc(html, func(m string) string {
		sub := externalA.FindStringSubmatch(m)
		attrs := sub[1]
		if regexp.MustCompile(`\starget=|^target=`).MatchString(attrs) {
			return m
		}
		return `<a ` + attrs + ` target="_blank" rel="noopener noreferrer">`
	})
}
