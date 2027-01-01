package chat

import (
	"reflect"
	"strings"
	"testing"
)

func keysOf(b *Blocked) map[string][]string {
	m := map[string][]string{}
	for _, c := range b.Choices {
		m[c.Label] = c.Keys
	}
	return m
}

func labels(b *Blocked) string {
	var l []string
	for _, c := range b.Choices {
		l = append(l, c.Label)
	}
	return strings.Join(l, "|")
}

func TestOpenCodeQuestions(t *testing.T) {
	for _, c := range []struct {
		file, question, labels, nav, next string
		multi, writing                    bool
	}{
		{"question", "Which size?", "Small|Large|Type your own answer", "back next skip", "", false, false},
		{"question-multi", "Which toppings?", "Cheese|Olives|Onion|Type your own answer", "back next skip", "right", true, false},
		{"question-writing", "Which toppings?", "Cheese|Olives|Onion|Type your own answer", "back next", "right", true, true},
	} {
		b := ChoicePrompt(fixture(t, "opencode-"+c.file+".screen.txt"))
		if b == nil {
			t.Fatalf("%s: no menu", c.file)
		}
		if b.Question != c.question || labels(b) != c.labels || strings.Join(b.Nav, " ") != c.nav || b.NextKey != c.next || b.Multi != c.multi || b.Writing != c.writing || !b.Direct {
			t.Errorf("%s: %+v", c.file, b)
		}
		if last := b.Choices[len(b.Choices)-1]; !last.WriteIn || b.Choices[0].WriteIn {
			t.Errorf("%s: only the last option takes text: %+v", c.file, b.Choices)
		}
	}
	b := ChoicePrompt(fixture(t, "opencode-question-multi.screen.txt"))
	if *b.Choices[0].Checked || !*b.Choices[1].Checked {
		t.Errorf("ticks: %+v", b.Choices)
	}
}

func TestOpenCodeReviewSubmits(t *testing.T) {
	b := ChoicePrompt(fixture(t, "opencode-question-review.screen.txt"))
	if b == nil || b.Question != "Size: Small\nToppings: Olives" || !reflect.DeepEqual(keysOf(b), map[string][]string{"Submit answers": {"enter"}}) || !reflect.DeepEqual(b.Nav, []string{"back"}) {
		t.Fatalf("%+v", b)
	}
}

func TestOpenCodeSingleQuestion(t *testing.T) {
	screen := "     → Asked 1 question\n\n  ┃\n  ┃  Questions\n  ┃\n  ┃  Which colour?\n  ┃\n  ┃  1. Red ✓\n  ┃     The colour red\n  ┃  2. Blue\n  ┃\n  ┃  ↑↓ select  enter submit  esc dismiss\n  ┃\n"
	b := ChoicePrompt(screen)
	if b == nil || b.Question != "Which colour?" || labels(b) != "Red|Blue" || b.Choices[0].Checked == nil || !*b.Choices[0].Checked || !reflect.DeepEqual(b.Nav, []string{"skip"}) {
		t.Fatalf("%+v", b)
	}
	if got := CutChoice(screen); strings.Contains(got, "┃") || !strings.Contains(got, "Asked 1 question") {
		t.Errorf("cut: %q", got)
	}
}

func TestOpenCodePermission(t *testing.T) {
	b := ChoicePrompt(fixture(t, "opencode-permission-colour.screen.txt"))
	want := map[string][]string{"Allow once": {"enter"}, "Always allow": {"right", "enter"}, "Reject": {"esc"}}
	if b == nil || b.Question != "Permission required\n$ touch picked.txt" || !reflect.DeepEqual(keysOf(b), want) || b.Selected != "1" || NeedsColour(b) {
		t.Fatalf("%+v", b)
	}
	b = ChoicePrompt(fixture(t, "opencode-permission-edit-colour.screen.txt"))
	if b == nil || !strings.Contains(b.Question, "→ Edit notes.md") || !strings.Contains(b.Question, "3 + three") || !reflect.DeepEqual(keysOf(b), want) {
		t.Fatalf("%+v", b)
	}
}

// Somebody moved the highlight in the terminal: "Allow once" must still press "Allow once".
func TestOpenCodePermissionFollowsTheHighlight(t *testing.T) {
	const on, off, end = "\x1b[48;2;250;178;131m", "\x1b[48;2;30;30;30m", "\x1b[0m\n"
	row := func(a, b, c string) string {
		return "  ┃  △ Permission required\n  ┃\n  ┃  $ make\n  ┃\n  ┃ " + a + " Allow once " + b + " Always allow " + c + " Reject " + off + "   ⇆ select  enter confirm" + end + "  ┃\n"
	}
	b := ChoicePrompt(row(off, on, off))
	if b == nil || b.Selected != "2" || !reflect.DeepEqual(keysOf(b), map[string][]string{"Allow once": {"left", "enter"}, "Always allow": {"enter"}, "Reject": {"esc"}}) {
		t.Fatalf("%+v", b)
	}
	if b = ChoicePrompt(row(off, off, on)); b == nil || !reflect.DeepEqual(keysOf(b)["Allow once"], []string{"left", "left", "enter"}) {
		t.Fatalf("%+v", b)
	}
}

// Without colours the highlighted button is unknown, and a guess could allow for good.
func TestOpenCodePermissionWithoutColoursOnlyRejects(t *testing.T) {
	b := ChoicePrompt(fixture(t, "opencode-permission.screen.txt"))
	if b == nil || !reflect.DeepEqual(keysOf(b), map[string][]string{"Reject": {"esc"}}) || !NeedsColour(b) {
		t.Fatalf("%+v", b)
	}
}

func TestOpenCodeComposerAndMessagesAreNoMenu(t *testing.T) {
	for _, s := range []string{
		"  ┃\n  ┃  Pick one:\n  ┃  1. Red\n  ┃  2. Blue\n  ┃\n",
		"  ┃  △ Permission required\n  ┃  $ make\n  ┃\n\n     Done.\n\n  ┃\n  ┃  Build · Model\n  ╹▀▀▀▀\n  /work/app  ctrl+p commands\n",
	} {
		if b := ChoicePrompt(s); b != nil {
			t.Errorf("%q: %+v", s, b)
		}
	}
}

func TestKaryaApproval(t *testing.T) {
	raw := fixture(t, "karya-approve.screen.txt")
	b := ChoicePrompt(raw)
	if b == nil || b.Question != "Allow bash?\ntouch picked.txt" || labels(b) != "Yes|Always|No" || b.Selected != "1" || b.Direct || b.Multi {
		t.Fatalf("%+v", b)
	}
	if got := CutChoice(raw); strings.Contains(got, "Allow bash {\"command\":\"touch picked.txt\"}?     ") || strings.Contains(got, "↑↓ choose") {
		t.Errorf("cut: %q", got)
	}
}

func karyaBox(lines ...string) string {
	return "  ◌ question  questions=[Pick a colour?]  running\n  ╭────────╮\n  │ " + strings.Join(lines, " │\n  │ ") + " │\n  ╰────────╯\n   ✻ Working… (3s · esc to interrupt)\n\n  ┃  › Ask anything, or / for commands\n"
}

func TestKaryaQuestions(t *testing.T) {
	b := ChoicePrompt(karyaBox("? Pick a colour?", "", "  Red  (r)", "❯ Dark blue  (d)", "", "↑↓ choose · enter confirm · or type an answer"))
	if b == nil || b.Question != "Pick a colour?" || labels(b) != "Red|Dark blue" || b.Selected != "2" {
		t.Fatalf("%+v", b)
	}
	b = ChoicePrompt(karyaBox("?", "", "❯ Allow  (y)", "  Deny  (n)", "", "↑↓ choose · enter confirm · or type what to do instead (refuses this call)"))
	if b == nil || b.Question != "Pick a colour?" || labels(b) != "Allow|Deny" {
		t.Fatalf("%+v", b)
	}
	b = ChoicePrompt("  ◌ question  questions=[Pick a colour: red\n  or blue?]  running\n" + strings.SplitN(karyaBox("?", "", "❯ Allow  (y)", "  Deny  (n)", "", "↑↓ choose · enter confirm · or type what"), "\n", 2)[1])
	if b == nil || b.Question != "Pick a colour: red or blue?" {
		t.Fatalf("%+v", b)
	}
	for in, want := range map[string]string{
		`{"command":"make","description":"Build it"}`: "Allow bash?\nmake\n\nBuild it",
		`{"command":"make","cwd":"/"}`:                `Allow bash {"command":"make","cwd":"/"}?`,
	} {
		b = ChoicePrompt(karyaBox("? Allow bash "+in+"?", "", "❯ yes  (y)", "  no  (n)", "", "↑↓ choose · enter confirm · or type what"))
		if b == nil || b.Question != want {
			t.Errorf("%s: %+v", in, b)
		}
	}
	// A wrapped call stays as Karya drew it.
	b = ChoicePrompt(karyaBox("? Allow bash {\"command\":\"rm -r", "build\"}?", "", "❯ yes  (y)", "  no  (n)", "", "↑↓ choose · enter confirm · or type what"))
	if b == nil || b.Question != "Allow bash {\"command\":\"rm -r\nbuild\"}?" {
		t.Fatalf("%+v", b)
	}
}
