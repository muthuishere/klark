package chat

import (
	"encoding/json"
	"strings"
	"unicode/utf8"
)

// The menus of OpenCode and Karya, which look nothing like the numbered prompts in choices.go.
//
// OpenCode draws both in a "┃" block at the bottom: a question form ("1. Red ... ↑↓ select  enter submit  esc
// dismiss", with a tab per question when there are several) and "△ Permission required" over a row of buttons whose
// highlighted one differs only in colour. Karya draws a box: "? <prompt>", "❯ yes  (y)" lines and a key hint.

var (
	ocForm     = rx(`(?:↑↓ select|⇆ tab)\s.*\besc (dismiss|close)\b|\benter \w+\s+esc (dismiss|close)\b`)
	ocFormOpt  = rx(`^\s*(\d{1,2})\.\s+(\S.*)$`)
	ocPerm     = rx(`^\s*△ Permission required\s*$`)
	ocPermKeys = rx(`⇆ select\s+enter confirm`)
	ocButtons  = rx(`^\s*(Allow once)(?:\s+(Always allow))?\s+(Reject)\b`)
	ocWriteIn  = "Type your own answer"

	karyaHint  = rx(`↑↓ choose · enter confirm`)
	karyaOpt   = rx(`^(❯\s*)?(\S.*?)\s{2,}\((.)\)$`)
	karyaAllow = rx(`^Allow (\S+) (\{.*\})\?$`)
	karyaAsked = rx(`^\s*\S\s+question\s+questions=\[(.*)\]\s+running\s*$`)
)

// ocSidebarCol is the column where OpenCode's right sidebar starts, 0 without one.
func ocSidebarCol(lines []string) int {
	col := 0
	for _, l := range lines {
		if loc := ocSidebar.FindStringSubmatchIndex(l); loc != nil {
			c := utf8.RuneCountInString(l[:loc[2]])
			if c > 40 && (col == 0 || c < col) {
				col = c
			}
		}
	}
	return col
}

// findOpenCode reads OpenCode's question form or permission prompt: the line where its block starts, or -1.
func findOpenCode(lines []string) (int, *Blocked) {
	end := len(lines)
	for end > 0 && strings.TrimSpace(StripAnsi(lines[end-1])) == "" {
		end--
	}
	start := end
	for start > 0 && ocBar.MatchString(StripAnsi(lines[start-1])) {
		start--
	}
	if start == end {
		return -1, nil
	}
	plain := make([]string, end)
	for i, l := range lines[:end] {
		plain[i] = strings.TrimRight(StripAnsi(l), " \t\r")
	}
	col := ocSidebarCol(plain)
	var body []string
	foot := -1
	for i := start; i < end; i++ {
		l := ocBar.FindStringSubmatch(strings.TrimRight(runeCut(plain[i], col), " "))[1]
		if strings.TrimSpace(l) != "" {
			foot = len(body)
		}
		body = append(body, l)
	}
	if foot < 0 {
		return -1, nil
	}
	for i, l := range body {
		if ocPerm.MatchString(l) {
			if b := ocPermission(body[i+1:foot+1], lines[start+i+1:start+foot+1]); b != nil {
				return start, b
			}
			return -1, nil
		}
	}
	if !ocForm.MatchString(body[foot]) {
		return -1, nil
	}
	if b := ocQuestion(body[:foot], body[foot]); b != nil {
		return start, b
	}
	return -1, nil
}

// ocQuestion reads the form's body and footer. A digit answers (or ticks); left and right change the question.
func ocQuestion(body []string, footer string) *Blocked {
	b := &Blocked{Direct: true, Writing: strings.Contains(footer, "esc close")}
	tabs := strings.Contains(footer, "⇆ tab")
	one := -1
	for i, l := range body {
		if m := ocFormOpt.FindStringSubmatch(l); m != nil && m[1] == "1" {
			one = i
		}
	}
	if one < 0 {
		// The last tab: the answers so far, and enter sends them.
		if !tabs || !strings.Contains(footer, "enter submit") {
			return nil
		}
		b.Direct, b.Selected, b.Nav = false, "1", []string{"back"}
		b.Question = lastParagraph(body)
		b.Choices = []Choice{{Key: "1", Label: "Submit answers", Keys: []string{"enter"}}}
		b.Options = []Option{{Label: "Submit answers", Enter: true}}
		return b
	}
	for _, l := range body[one:] {
		m := ocFormOpt.FindStringSubmatch(l)
		if m == nil || m[1] != itoa(len(b.Choices)+1) {
			continue // an option's description
		}
		c := newChoice(m[1], m[2])
		if c.Checked != nil {
			b.Multi = true
		} else if rest, picked := strings.CutSuffix(c.Label, "✓"); picked {
			on := true
			c.Label, c.Checked = strings.TrimSpace(rest), &on
		}
		c.WriteIn = c.Label == ocWriteIn
		b.Choices = append(b.Choices, c)
	}
	if b.Writing && len(b.Choices) > 0 {
		b.Choices[len(b.Choices)-1].WriteIn = true
	}
	for _, c := range b.Choices {
		b.Options = append(b.Options, Option{Label: c.Key + ". " + c.Label, Send: c.Key})
	}
	b.Question = lastParagraph(body[:one])
	if tabs {
		b.Nav = []string{"back", "next"}
		if b.Multi { // enter would only tick
			b.NextKey = "right"
		}
	}
	if !b.Writing {
		b.Nav = append(b.Nav, "skip")
	}
	return b
}

// lastParagraph is the last block of text without a blank line in it.
func lastParagraph(lines []string) string {
	var q []string
	for i := len(lines) - 1; i >= 0; i-- {
		l := strings.TrimSpace(lines[i])
		if l == "" {
			if len(q) > 0 {
				break
			}
			continue
		}
		q = append([]string{l}, q...)
	}
	return strings.Join(q, "\n")
}

// ocPermission reads the lines under "△ Permission required"; raw is the same lines with their colours. The two
// "allow" buttons need the highlighted one to be known, so that a tap never lands on "Always allow" by mistake:
// without colours only Reject is offered (see NeedsColour).
func ocPermission(body, raw []string) *Blocked {
	at := -1
	hint := false
	for i, l := range body {
		if ocButtons.MatchString(l) {
			at = i
		}
		hint = hint || ocPermKeys.MatchString(l)
	}
	if at < 0 || !hint {
		return nil
	}
	b := &Blocked{Question: "Permission required"}
	if text := unindent(body[:at]); text != "" {
		b.Question += "\n" + text
	}
	var labels []string
	for _, l := range ocButtons.FindStringSubmatch(body[at])[1:] {
		if l != "" {
			labels = append(labels, l)
		}
	}
	on := highlighted(raw[at], labels)
	for i, label := range labels {
		c := Choice{Key: itoa(i + 1), Label: label}
		switch {
		case label == "Reject":
			c.Keys = []string{"esc"}
		case on < 0:
			continue
		default:
			for n := on; n < i; n++ {
				c.Keys = append(c.Keys, "right")
			}
			for n := on; n > i; n-- {
				c.Keys = append(c.Keys, "left")
			}
			c.Keys = append(c.Keys, "enter")
		}
		if i == on {
			b.Selected = c.Key
		}
		b.Choices = append(b.Choices, c)
	}
	return b
}

// unindent joins lines without their common indentation and the blank lines around them.
func unindent(lines []string) string {
	indent := -1
	for _, l := range lines {
		if n := len(l) - len(strings.TrimLeft(l, " ")); strings.TrimSpace(l) != "" && (indent < 0 || n < indent) {
			indent = n
		}
	}
	out := make([]string, len(lines))
	for i, l := range lines {
		out[i] = strings.TrimRight(l[min(len(l), max(indent, 0)):], " ")
	}
	return strings.Trim(strings.Join(out, "\n"), "\n")
}

// highlighted is the index of the label drawn on another background than the end of the line, or -1.
func highlighted(raw string, labels []string) int {
	var text strings.Builder
	var bgs []string // per byte of text
	bg := ""
	for i := 0; i < len(raw); {
		if strings.HasPrefix(raw[i:], "\x1b[") {
			j := i + 2
			for j < len(raw) && (raw[j] < 0x40 || raw[j] > 0x7e) {
				j++
			}
			if j < len(raw) && raw[j] == 'm' {
				bg = sgrBackground(bg, raw[i+2:j])
			}
			i = j + 1
			continue
		}
		text.WriteByte(raw[i])
		bgs = append(bgs, bg)
		i++
	}
	s := text.String()
	base := strings.LastIndex(s, "confirm")
	if base < 0 {
		base = strings.LastIndex(s, "Reject") + len("Reject") + 2 // a narrow screen puts the keys on their own line
	}
	if base >= len(bgs) {
		return -1
	}
	on, from := -1, 0
	for i, l := range labels {
		at := strings.Index(s[from:], l)
		if at < 0 {
			return -1
		}
		at += from
		from = at + len(l)
		if bgs[at] != bgs[base] {
			if on >= 0 {
				return -1
			}
			on = i
		}
	}
	return on
}

// sgrBackground applies one SGR sequence's parameters to the current background.
func sgrBackground(bg, params string) string {
	p := strings.Split(params, ";")
	for i := 0; i < len(p); i++ {
		switch n := p[i]; {
		case n == "" || n == "0" || n == "49":
			bg = ""
		case n == "38" || n == "48":
			size := 2
			if i+1 < len(p) && p[i+1] == "2" {
				size = 4
			}
			to := min(len(p), i+1+size)
			if n == "48" {
				bg = strings.Join(p[i+1:to], ";")
			}
			i = to - 1
		case len(n) == 2 && n[0] == '4' || len(n) == 3 && n[:2] == "10":
			bg = n
		}
	}
	return bg
}

// NeedsColour says that a screen read without colours shows a menu whose highlighted button is unknown, so it has
// to be read again with them.
func NeedsColour(b *Blocked) bool {
	return b != nil && b.Selected == "" && len(b.Choices) == 1 && b.Choices[0].Label == "Reject"
}

// findKarya reads Karya's permission or question box: the line where it starts, or -1.
func findKarya(lines, plain []string) (int, *Blocked) {
	hint := -1
	for i := len(plain) - 1; i >= 0 && i >= len(plain)-20; i-- {
		if karyaHint.MatchString(plain[i]) {
			hint = i
			break
		}
	}
	top := hint - 1
	for ; top >= 0; top-- {
		if strings.HasPrefix(strings.TrimSpace(StripAnsi(lines[top])), "╭") {
			break
		}
	}
	if hint < 0 || top < 0 {
		return -1, nil
	}
	body := plain[top+1 : hint]
	first := len(body)
	for first > 0 && (body[first-1] == "" || karyaOpt.MatchString(body[first-1])) {
		first--
	}
	b := &Blocked{}
	for _, l := range body[first:] {
		m := karyaOpt.FindStringSubmatch(l)
		if m == nil {
			continue
		}
		label := m[2]
		switch label {
		case "yes", "always", "no":
			label = strings.ToUpper(label[:1]) + label[1:]
		}
		key := itoa(len(b.Choices) + 1)
		if m[1] != "" {
			b.Selected = key
		}
		b.Choices = append(b.Choices, Choice{Key: key, Label: label})
		b.Options = append(b.Options, Option{Label: label, Send: m[3]})
	}
	if len(b.Choices) == 0 || b.Selected == "" {
		return -1, nil
	}
	q := strings.TrimSpace(strings.TrimPrefix(strings.TrimSpace(strings.Join(body[:first], "\n")), "?"))
	if q == "" { // an empty prompt: the call above the box says what it is about
		call := "" // it may wrap
		for i := top - 1; i >= 0 && i >= top-6; i-- {
			call = strings.TrimSpace(StripAnsi(lines[i])) + " " + call
			if m := karyaAsked.FindStringSubmatch(call); m != nil {
				q = m[1]
				break
			}
		}
	}
	b.Question = karyaPrompt(q)
	return top, b
}

// karyaPrompt puts a command on its own line instead of in JSON. A prompt that wrapped is left as drawn: where it
// was cut cannot be known, and what is approved must not be changed.
func karyaPrompt(q string) string {
	m := karyaAllow.FindStringSubmatch(q)
	if m == nil {
		return q
	}
	var in map[string]any
	if json.Unmarshal([]byte(m[2]), &in) != nil {
		return q
	}
	c, ok := in["command"].(string)
	about, described := in["description"].(string)
	if !ok || len(in) > 2 || len(in) == 2 && !described {
		return q // something else is approved too: show all of it
	}
	if described {
		c += "\n\n" + about
	}
	return "Allow " + m[1] + "?\n" + c
}
