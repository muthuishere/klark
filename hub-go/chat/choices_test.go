package chat

import (
	"reflect"
	"regexp"
	"slices"
	"strings"
	"testing"
)

func TestChoicePromptsFromAgentScreens(t *testing.T) {
	cases := []struct {
		file, agent, selected, question string
		labels                          []string
	}{
		{"agy-choice.screen.txt", "agy", "1", "File access\nRead: /Users/me/notes/todo.md\nReason: outside workspace",
			[]string{"Yes, allow access", "Yes, and always allow non-workspace access", "No, deny access"}},
		{"claude-choice.screen.txt", "claude", "1", "Bash command",
			[]string{"Yes", "Yes, and don't ask again for rm commands in /Users/me/app", "No, and tell Claude what to do differently (esc)"}},
		{"codex-choice.screen.txt", "codex", "1", "Would you like to run the following command?",
			[]string{"Yes, proceed (y)", "Yes, and don't ask again for this command (a)", "No, and tell Codex what to do differently (esc)"}},
	}
	for _, c := range cases {
		raw := fixture(t, c.file)
		b := ChoicePrompt(raw)
		if b == nil {
			t.Fatalf("%s: no choice prompt", c.file)
		}
		if b.Selected != c.selected || len(b.Choices) != len(c.labels) {
			t.Fatalf("%s: %+v", c.file, b)
		}
		for i, l := range c.labels {
			if b.Choices[i].Key != itoa(i+1) || b.Choices[i].Label != l {
				t.Errorf("%s choice %d: %+v", c.file, i, b.Choices[i])
			}
		}
		if !strings.Contains(b.Question, strings.Split(c.question, "\n")[0]) {
			t.Errorf("%s question %q", c.file, b.Question)
		}
		// The menu never shows up as transcript turns (option 1 used to be a user bubble).
		for _, it := range ScreenItems(Transform(c.agent, raw)) {
			if strings.Contains(it.Text+it.HTML, "1. Yes") || strings.Contains(it.Text+it.HTML, "Yes, allow access") {
				t.Errorf("%s: choice line in transcript item %+v", c.file, it)
			}
		}
	}
	// The question keeps the context the menu is about: agy's path, claude's command.
	if b := ChoicePrompt(fixture(t, "agy-choice.screen.txt")); b.Question != "File access\nRead: /Users/me/notes/todo.md\nReason: outside workspace\n\nAllow access to this file?" {
		t.Errorf("agy question %q", b.Question)
	}
	if b := ChoicePrompt(fixture(t, "claude-choice.screen.txt")); !strings.Contains(b.Question, "rm -rf build") || !strings.HasSuffix(b.Question, "Do you want to proceed?") {
		t.Errorf("claude question %q", b.Question)
	}
	// codex: the reply above the question stays in the transcript.
	items := ScreenItems(Transform("codex", fixture(t, "codex-choice.screen.txt")))
	if len(items) == 0 || !strings.Contains(items[len(items)-1].Text+items[len(items)-1].HTML, "remove the build directory") {
		t.Errorf("codex transcript %+v", items)
	}
}

func TestChoicePromptIgnoresOrdinaryLists(t *testing.T) {
	for _, s := range []string{
		"Steps:\n1. Install\n2. Build\n3. Run\n\nDone.\n> ",
		"Here is the plan\n1. Read\n2. Write",                     // numbered list without marker or hint
		"> 1. only one option\n↑/↓ navigate",                      // a single option is not a menu
		"❯ 2. Yes\n  3. No\nEsc to cancel",                        // must start at 1
		"❯ 1. Yes\n  2. No\n" + strings.Repeat("text line\n", 12), // scrolled away: not live
	} {
		if b := ChoicePrompt(s); b != nil {
			t.Errorf("%q: unexpected %+v", s, b)
		}
	}
	for _, f := range []string{"agy.screen.txt", "claude-code.screen.txt", "codex.screen.txt", "devin.screen.txt", "generic-shell.screen.txt"} {
		if b := ChoicePrompt(fixture(t, f)); b != nil {
			t.Errorf("%s: unexpected %+v", f, b)
		}
	}
}

func TestChoicePromptSelectedNotFirst(t *testing.T) {
	b := ChoicePrompt("Pick one\n  1. Alpha\n› 2. Beta\n  3. Gamma\n")
	if b == nil || b.Selected != "2" || b.Question != "Pick one" {
		t.Fatalf("%+v", b)
	}
}

func TestAgyQuestionMenu(t *testing.T) {
	const (
		q1   = "Which storage should the notes app use? It must work offline and sync later."
		q2   = "Which platforms do we ship first?"
		long = "SQLite with a write-ahead log, because it is one file, survives crashes, and can be copied to another machine while the app is running without locking"
	)
	cases := []struct {
		file, step, question, selected string
		multi, writing                 bool
		nav                            []string
		labels                         []string // "[x] " and "[ ] " show the box
	}{
		{"single", "1/3", q1, "1", false, false, []string{"next", "skip"},
			[]string{"SQLite with a write-ahead log, because it is one file and survives crashes", "Plain Markdown files in a folder", "Postgres", "Write-in..."}},
		{"writein-open", "1/3", q1, "4", false, true, []string{"back", "submit"},
			[]string{"SQLite with a write-ahead log, because it is one file and survives crashes", "Plain Markdown files in a folder", "Postgres", "Write-in..."}},
		{"writein-given", "1/3", q1, "4", false, false, []string{"next", "skip"},
			[]string{"SQLite with a write-ahead log, because it is one file and survives crashes", "Plain Markdown files in a folder", "Postgres", "[x] a plain folder of files"}},
		{"multi", "2/3", q2, "3", true, false, []string{"back", "next", "skip", "submit"},
			[]string{"[x] macOS", "[ ] Linux", "[x] Windows", "[ ] Web", "Write-in..."}},
		{"last", "3/3", "Dark mode?", "1", false, false, []string{"back", "skip", "submit"}, []string{"Yes", "No", "Write-in..."}},
		{"long", "1/2", q1, "1", false, false, []string{"next", "skip"}, []string{long, "Plain Markdown files in a folder", "Write-in..."}},
		{"narrow-multi", "2/2", "Which platforms do we ship first, given that the team is two people and the release is in March?", "3", true, true,
			[]string{"back", "submit"}, []string{"[x] macOS, because the team uses it every day and can test it", "[ ] Linux", "Write-in..."}},
	}
	for _, c := range cases {
		raw := fixture(t, "agy-question-"+c.file+".screen.txt")
		b := ChoicePrompt(raw)
		if b == nil {
			t.Fatalf("%s: no menu", c.file)
		}
		if b.Step != c.step || b.Question != c.question || b.Selected != c.selected || b.Multi != c.multi || b.Writing != c.writing || !b.Direct || !slices.Equal(b.Nav, c.nav) {
			t.Errorf("%s: %+v", c.file, b)
		}
		var labels []string
		for i, ch := range b.Choices {
			l := ch.Label
			if ch.Checked != nil {
				l = map[bool]string{true: "[x] ", false: "[ ] "}[*ch.Checked] + l
			}
			labels = append(labels, l)
			if ch.WriteIn != (i == len(b.Choices)-1) || ch.Recommended != (i == 0 && strings.HasPrefix(c.question, "Which storage")) {
				t.Errorf("%s choice %d: %+v", c.file, i, ch)
			}
		}
		if !slices.Equal(labels, c.labels) {
			t.Errorf("%s labels %q", c.file, labels)
		}
		cut := CutChoice(raw)
		if strings.Contains(cut, "Question") || strings.HasSuffix(strings.TrimSpace(cut), "─") || !strings.HasSuffix(strings.TrimSpace(cut), "?") {
			t.Errorf("%s cut tail %q", c.file, cut[max(0, len(cut)-200):])
		}
	}
	if b := ChoicePrompt(fixture(t, "agy-question-answered.screen.txt")); b != nil {
		t.Errorf("answered: %+v", b)
	}
	scrolled := fixture(t, "agy-question-last.screen.txt") + strings.Repeat("text line\n", 6)
	if b := ChoicePrompt(scrolled); b != nil {
		t.Errorf("scrolled away: %+v", b)
	}
}

func TestChoiceLongLabel(t *testing.T) {
	long := strings.Repeat("very long option ", 12) + "end"
	for _, s := range []string{
		"Question 1/1: Which?\n\n> 1. " + long + "\n  2. Short\n\n  ↑/↓ Navigate · enter Submit All · esc Skip",
		"Which?\n❯ 1. " + long + "\n  2. Short\nEnter to select",
	} {
		if b := ChoicePrompt(s); b == nil || len(b.Choices) != 2 || b.Choices[0].Label != long || b.Choices[1].WriteIn {
			t.Errorf("%+v", b)
		}
	}
}

func TestChoiceMarks(t *testing.T) {
	b := ChoicePrompt("Which?\n❯ 1. [ ] Alpha (Recommended)\n  2. [✔] Beta\nEnter to select")
	if b == nil || !b.Multi || b.Direct || b.Choices[0].Label != "Alpha" || !b.Choices[0].Recommended || !*b.Choices[1].Checked {
		t.Fatalf("%+v", b)
	}
}

func TestAgyApprovals(t *testing.T) {
	cases := []struct {
		file    string
		want    []string // in this order
		choices int
	}{
		{"command", []string{"Requesting permission for:\n   rm made-by-agy.txt", "Run this command?"}, 4},
		{"command-long", []string{"python3 - <<EOF", "number 3", "(20 lines hidden)", "Run this command?"}, 4},
		{"edit", []string{"/work/app/notes.md  +1 -1\n  1  -  - alpha\n  1  +  - omega", "Accept this file edit?"}, 2},
		{"edit-long", []string{"/work/app/notes.md  +15 -1", "- item 1\n", "- item 14", "Accept this file edit?"}, 2},
	}
	for _, c := range cases {
		raw := fixture(t, "agy-approve-"+c.file+".screen.txt")
		b := ChoicePrompt(raw)
		if b == nil {
			t.Fatalf("%s: no menu", c.file)
		}
		if !strings.HasPrefix(b.Question, c.want[0][:8]) && c.file != "command-long" {
			t.Errorf("%s starts with %q", c.file, b.Question)
		}
		at := 0
		for _, w := range c.want {
			i := strings.Index(b.Question[at:], w)
			if i < 0 {
				t.Fatalf("%s: %q is missing (or out of order) in %q", c.file, w, b.Question)
			}
			at += i
		}
		if len(b.Choices) != c.choices || b.Selected != "1" || b.Multi || b.Direct || strings.Contains(b.Question, "auto-approve") {
			t.Errorf("%s: %+v", c.file, b)
		}
		if cut := CutChoice(raw); strings.Contains(cut, "Accept this") || strings.Contains(cut, "Run this command") || strings.Contains(cut, "Pending edit") {
			t.Errorf("%s stays in the transcript: %q", c.file, cut)
		}
	}
}

// A narrow terminal wraps a long command: all of it must be there to approve, and a top that is off the screen says so.
func TestAgyApprovalShowsAllOfIt(t *testing.T) {
	rule := strings.Repeat("─", 40)
	body := "Requesting permission for:\n   rm -rf build\n" + strings.Repeat("   ---\n", 3) + strings.Repeat("   echo step\n\n", 20) + "\nRun this command?\n> 1. Yes, run command\n  2. No, cancel\n\n  ↑/↓ Navigate · tab Amend\nesc to cancel"
	if b := ChoicePrompt("● Ran (x)\n\nCommand\n" + rule + "\n\n" + body); b == nil || !strings.HasPrefix(b.Question, "Requesting permission for:\n   rm -rf build") {
		t.Fatalf("%+v", b)
	}
	if b := ChoicePrompt(body[strings.Index(body, "   echo"):]); b == nil || !strings.HasPrefix(b.Question, "…\n") {
		t.Fatalf("cut off: %+v", b)
	}
}

func TestAgyGoingBackShowsTheEarlierPick(t *testing.T) {
	b := ChoicePrompt("Question 1/2: Pick a colour\n\n  1. Red\n> 2. ✓ Blue\n  3. Write-in...\n\n  ↑/↓ Navigate · → Next · enter Select · esc Skip")
	if b == nil || b.Multi || b.Choices[0].Checked != nil || b.Choices[1].Label != "Blue" || b.Choices[1].Checked == nil || !*b.Choices[1].Checked || b.Choices[1].WriteIn || !b.Choices[2].WriteIn {
		t.Fatalf("%+v", b)
	}
}

// agy 1.6.7 writes its key hints in lower case; every menu must read the same.
func TestAgyLowerCaseFooters(t *testing.T) {
	hints := regexp.MustCompile("(?m)^.*(↑/↓ Navigate|enter Submit).*$")
	for _, f := range []string{"question-single", "question-writein-open", "question-writein-given", "question-multi", "question-last", "question-long",
		"question-narrow-multi", "approve-command", "approve-command-long", "approve-edit", "approve-edit-long"} {
		raw := fixture(t, "agy-"+f+".screen.txt")
		lower := hints.ReplaceAllStringFunc(raw, strings.ToLower)
		if lower == raw {
			t.Fatalf("%s: no key hints found", f)
		}
		if a, b := ChoicePrompt(raw), ChoicePrompt(lower); b == nil || !reflect.DeepEqual(a, b) {
			t.Errorf("%s: %+v, in lower case %+v", f, a, b)
		}
	}
}
