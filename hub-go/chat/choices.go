package chat

import (
	"strings"
	"unicode/utf8"
)

// Choice prompts: the numbered, arrow-selected menus agents draw at the bottom of the pane when they wait for an
// answer (claude "Do you want to proceed? ❯ 1. Yes", codex "› 1. Yes, proceed", agy "Allow access to this file?
// 1. Yes, allow access … ↑/↓ Navigate", devin "❯ 1 file.mp3 … ↑↓ navigate"). They are found on the plain screen,
// shown as buttons, and cut out of the transcript so an option line never becomes a user bubble.

// Choice is one numbered option of a choice prompt.
type Choice struct {
	Key         string `json:"key"`
	Label       string `json:"label"`
	Checked     *bool  `json:"checked,omitempty"` // set when the option has a box (or is a given write-in)
	WriteIn     bool   `json:"writeIn,omitempty"` // picking it opens a text field
	Recommended bool   `json:"recommended,omitempty"`
	// Keys are the exact keys that pick it, for a menu that arrows down or the digit do not work on.
	Keys []string `json:"keys,omitempty"`
}

var (
	choiceLine = rx(`^\s*([❯›>▶➜→●]\s*)?(?:[·•]\s*)?(\d{1,2})(?:[.)]\s+|\s+)(\S.*?)\s*$`)
	choiceHint = ri(`↑\s*/?\s*↓|esc to cancel|enter to (?:select|confirm)|⏎\s*select|\bnavigate\b|tab to amend`)
	choiceRule = rx(`^[\s─━═╌┄\-_╭╮╰╯┌┐└┘├┤]*$`)
	choiceBox  = rx(`^\[([ xX✓✔*])\]\s*`)
	choiceRec  = ri(`^\(recommended\)\s*|\s*\(recommended\)$`)
	// agy's question menu: "Question 1/3: ...", "1. ..." options, a key footer.
	agyHeader = rx(`^Question (\d{1,2})/(\d{1,2}):\s*(.*)$`)
	agyOption = rx(`^([❯›>]\s*)?(\d{1,2})\.\s+(\S.*)$`)
	agyFooter = ri(`↑/↓ navigate|enter submit|esc back|esc skip`) // 1.6.6 writes "Navigate", 1.6.7 "navigate"
	// The footer of agy's command and file edit approvals, and the line that only repeats a key.
	agyApproval = ri(`↑/↓ navigate · (tab amend|f full diff)`)
	agyAutoHint = ri(`^\s*shift\+tab to auto-approve`)
	agyRule     = rx(`^─{10,}$`)
)

// newChoice reads the box and the "(Recommended)" mark off an option's label.
func newChoice(key, label string) Choice {
	c := Choice{Key: key}
	label = strings.TrimSpace(label)
	if m := choiceBox.FindStringSubmatch(label); m != nil {
		on := m[1] != " "
		c.Checked, label = &on, label[len(m[0]):]
	}
	if choiceRec.MatchString(label) {
		c.Recommended, label = true, choiceRec.ReplaceAllString(label, "")
	}
	c.Label = label
	return c
}

// findQuestion reads agy's question menu: the line index where it starts (its title and rule included), or -1.
func findQuestion(plain []string) (int, *Blocked) {
	head := -1
	var h []string
	for i := len(plain) - 1; i >= 0 && i >= len(plain)-60; i-- {
		if h = agyHeader.FindStringSubmatch(plain[i]); h != nil {
			head = i
			break
		}
	}
	if head < 0 {
		return -1, nil
	}
	b := &Blocked{Step: h[1] + "/" + h[2], Direct: true}
	question := []string{h[3]}
	var keys, labels []string
	i := head + 1
	for ; i < len(plain); i++ {
		p := plain[i]
		if agyFooter.MatchString(p) || p == "Your answer:" {
			break
		}
		if m := agyOption.FindStringSubmatch(p); m != nil && m[2] == itoa(len(keys)+1) {
			keys, labels = append(keys, m[2]), append(labels, m[3])
			if m[1] != "" {
				b.Selected = m[2]
			}
			continue
		}
		if p == "" {
			if len(keys) > 0 {
				break // the options end at a blank line
			}
		} else if len(keys) == 0 {
			question = append(question, p)
		} else { // a wrapped option goes on, possibly at column 0
			labels[len(labels)-1] += " " + p
		}
	}
	footer, after := "", 0
	for ; i < len(plain); i++ {
		p := plain[i]
		switch {
		case p == "Your answer:":
			b.Writing = true
		case footer == "" && agyFooter.MatchString(p):
			footer = p
		case footer != "" && p != "":
			footer, after = footer+" "+p, after+1
		}
	}
	// Only the status line may follow the footer (either may wrap); more means the menu scrolled away.
	if len(keys) < 2 || footer == "" || after > 3 {
		return -1, nil
	}
	for n, key := range keys {
		c := newChoice(key, labels[n])
		rest, given := strings.CutPrefix(c.Label, "✓ ")
		// The write-in row comes last: "Write-in..." or "✓ what was typed".
		c.WriteIn = n == len(keys)-1 && (given || c.Label == "Write-in...")
		if c.Checked != nil {
			b.Multi = true
		} else if given { // the answer picked before going back
			on := true
			c.Label, c.Checked = rest, &on
		}
		b.Choices = append(b.Choices, c)
		b.Options = append(b.Options, Option{Label: key + ". " + c.Label, Send: key})
	}
	footer = strings.ToLower(footer)
	for _, n := range [][2]string{{"← back", "back"}, {"esc back", "back"}, {"→ next", "next"}, {"esc skip", "skip"}, {"enter submit", "submit"}} {
		if strings.Contains(footer, n[0]) {
			b.Nav = append(b.Nav, n[1])
		}
	}
	b.Question = strings.TrimSpace(strings.Join(question, " "))
	start := head
	for i := head - 1; i >= 0; i-- {
		p := plain[i]
		if p != "Question" && !choiceRule.MatchString(p) {
			break
		}
		start = i
		if p == "Question" {
			break
		}
	}
	return start, b
}

// plainChoiceLine strips ANSI and a surrounding box border.
func plainChoiceLine(s string) string {
	s = strings.TrimRight(StripAnsi(s), " \t\r")
	t := strings.TrimSpace(s)
	t = strings.TrimPrefix(t, "│")
	t = strings.TrimPrefix(t, "|")
	t = strings.TrimSuffix(t, "│")
	t = strings.TrimSuffix(t, "|")
	return strings.TrimSpace(t)
}

// findChoice locates a live choice prompt in the last lines of a screen. It answers the line index where the
// prompt (question included) starts, or -1. Strict on purpose: options must be numbered 1..n (n ≥ 2), sit at the
// bottom, and carry a selection marker or a navigation hint, so old numbered lists in the transcript never match.
func findChoice(lines []string) (int, *Blocked) {
	plain := make([]string, len(lines))
	for i, l := range lines {
		plain[i] = plainChoiceLine(l)
	}
	if at, b := findQuestion(plain); b != nil {
		return at, b
	}
	if at, b := findOpenCode(lines); b != nil {
		return at, b
	}
	if at, b := findKarya(lines, plain); b != nil {
		return at, b
	}
	from := len(plain) - 30
	if from < 0 {
		from = 0
	}
	// The last option "1." in the window starts the candidate run.
	one := -1
	for i := len(plain) - 1; i >= from; i-- {
		if m := choiceLine.FindStringSubmatch(plain[i]); m != nil && m[2] == "1" {
			one = i
			break
		}
	}
	if one < 0 {
		return -1, nil
	}
	b := &Blocked{}
	marked, hinted, approval := false, false, false
	last, next := one, 1
	for i := one; i < len(plain); i++ {
		p := plain[i]
		if p == "" {
			continue
		}
		if m := choiceLine.FindStringSubmatch(p); m != nil && m[2] == itoa(next) {
			key := m[2]
			c := newChoice(key, m[3])
			b.Multi = b.Multi || c.Checked != nil
			b.Choices = append(b.Choices, c)
			b.Options = append(b.Options, Option{Label: key + ". " + c.Label, Send: key})
			if m[1] != "" && b.Selected == "" {
				b.Selected, marked = key, true
			}
			last, next = i, next+1
			continue
		}
		if choiceHint.MatchString(p) {
			hinted = true
			approval = approval || agyApproval.MatchString(p)
			continue
		}
		// A description line under an option (indented in the raw screen) is allowed; anything else after the
		// options must be the footer, which is short.
		if i-last > 6 {
			return -1, nil
		}
	}
	if len(b.Choices) < 2 || (!marked && !hinted) {
		return -1, nil
	}
	if approval {
		start, q := approvalText(lines, plain, one)
		b.Question = q
		return start, b
	}
	// The question: the text right above option 1, at most 8 lines across at most two blank gaps, up to a rule
	// or a transcript line (a reply bullet or a prompt), which stays in the transcript.
	start, q, gaps := one, []string{}, 0
	for i := one - 1; i >= 0 && len(q) < 8; i-- {
		p := plain[i]
		if p == "" {
			if len(q) > 0 && q[0] != "" {
				if gaps == 2 {
					break
				}
				gaps++
				q = append([]string{""}, q...)
			}
			continue
		}
		if choiceRule.MatchString(p) {
			start = i
			break
		}
		if r, _ := utf8.DecodeRuneInString(p); strings.ContainsRune("•⏺●›>❯⎿✻", r) {
			break
		}
		q = append([]string{p}, q...)
		start = i
	}
	for len(q) > 0 && q[0] == "" {
		q = q[1:]
	}
	// A box top or rule right above the question goes with the prompt.
	if start > 0 && plain[start-1] != "" && choiceRule.MatchString(plain[start-1]) {
		start--
	}
	b.Question = strings.Join(q, "\n")
	return start, b
}

// approvalText is what agy asks to approve, above option 1: the whole command or diff, however long, down from the
// rule under its title, with its indentation. Without a rule the top is off the screen, and "…" says so.
func approvalText(lines, plain []string, one int) (start int, text string) {
	start = one
	for start > 0 && !agyRule.MatchString(plain[start-1]) {
		start--
	}
	var q []string
	indent := -1
	for _, l := range lines[start:one] {
		l = strings.TrimRight(StripAnsi(l), " \t\r")
		if agyAutoHint.MatchString(l) {
			continue
		}
		if n := len(l) - len(strings.TrimLeft(l, " ")); l != "" && (indent < 0 || n < indent) {
			indent = n
		}
		q = append(q, l)
	}
	for i := range q {
		q[i] = q[i][min(len(q[i]), max(indent, 0)):]
	}
	text = strings.Trim(strings.Join(q, "\n"), "\n")
	if start == 0 {
		return 0, "…\n" + text
	}
	start--                                // the rule
	if start > 0 && plain[start-1] != "" { // its title: "Command", "Pending edit"
		start--
	}
	return start, text
}

func itoa(n int) string {
	if n < 10 {
		return string(rune('0' + n))
	}
	return string(rune('0'+n/10)) + string(rune('0'+n%10))
}

// ChoicePrompt finds a choice prompt at the bottom of a screen (raw or cleaned); nil when there is none.
func ChoicePrompt(screen string) *Blocked {
	_, b := findChoice(strings.Split(screen, "\n"))
	return b
}

// CutChoice drops a choice prompt at the bottom of a screen, so the transcript does not show it as messages.
func CutChoice(screen string) string {
	lines := strings.Split(screen, "\n")
	if at, b := findChoice(lines); b != nil {
		return strings.Join(lines[:at], "\n")
	}
	return screen
}
