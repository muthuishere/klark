package chat

import (
	"encoding/json"
	"reflect"
	"strings"
	"testing"
)

func TestQuestionsFromAskTools(t *testing.T) {
	for _, in := range []any{
		map[string]any{"questions": []any{map[string]any{"question": "Which one?", "header": "Pick", "is_multi_select": true, "options": []any{"A", "B"}}}},
		map[string]any{"questions": []any{map[string]any{"question": "Which one?", "header": "Pick", "multiSelect": true,
			"options": []any{map[string]any{"label": "A", "description": "first"}, map[string]any{"label": "B"}}}}},
		`{"questions":"[{\"question\":\"Which one?\",\"header\":\"Pick\",\"multiple\":true,\"options\":[\"A\",\"B\"]}]"}`,
	} {
		it := ToItemFor("agy", map[string]any{"kind": "tool_use", "tool": "question", "input": in}, 0)
		want := []Question{{Question: "Which one?", Header: "Pick", Options: []string{"A", "B"}, Multi: true}}
		if !reflect.DeepEqual(it.Questions, want) {
			t.Errorf("%v: %+v", in, it.Questions)
		}
	}
}

func use(agent, tool string, input any) *Item {
	return ToItemFor(agent, map[string]any{"id": "u1", "role": "assistant", "kind": "tool_use", "tool": tool, "input": input}, 0)
}

func TestToolOpTable(t *testing.T) {
	cases := []struct{ agent, tool, op string }{
		{"claude", "Bash", "run"}, {"claude", "REPL", "run"}, {"claude", "Read", "read"}, {"claude", "Edit", "edit"}, {"claude", "MultiEdit", "edit"},
		{"claude", "Write", "write"}, {"claude", "Grep", "search"}, {"claude", "Glob", "search"}, {"claude", "WebFetch", "fetch"},
		{"claude", "WebSearch", "search"}, {"claude", "Agent", "agent"}, {"claude", "Task", "agent"}, {"claude", "TodoWrite", "todo"},
		{"claude", "BashOutput", "other"}, {"claude", "Poll", "other"}, {"claude", "mcp__srv__do", "other"},
		{"devin", "exec", "run"}, {"devin", "get_output", "other"}, {"devin", "apply_patch", "edit"}, {"devin", "edit", "edit"},
		{"devin", "read", "read"}, {"devin", "write", "write"}, {"devin", "todo_write", "todo"}, {"devin", "run_subagent", "agent"},
		{"devin", "find_file_by_name", "search"}, {"devin", "web_search", "search"}, {"devin", "skill", "other"},
		{"opencode", "shell", "run"}, {"opencode", "patch", "edit"}, {"opencode", "todowrite", "todo"}, {"opencode", "subagent", "agent"},
		{"opencode", "webfetch", "fetch"}, {"opencode", "glob", "search"},
		{"", "Bash", "run"}, {"", "patch", "edit"}, {"claude-code", "Edit", "edit"}, {"codex", "nonsense_tool", "other"},
	}
	for _, c := range cases {
		if op, _ := ToolOp(c.agent, c.tool); op != c.op {
			t.Errorf("%s/%s: op %q, want %q", c.agent, c.tool, op, c.op)
		}
	}
	if _, l := ToolOp("claude", "mcp__srv__do"); l != "do" {
		t.Errorf("mcp label %q", l)
	}
	if it := use("claude", "Frobnicate", map[string]any{"a": "b", "n": float64(3)}); it.Op != "other" || it.Label != "Frobnicate" || len(it.Args) != 2 {
		t.Errorf("unknown tool: %+v", it)
	}
}

func TestEditDiffFromOldNew(t *testing.T) {
	it := use("claude", "Edit", map[string]any{"file_path": "/a/b.go", "old_string": "a\nb\nc", "new_string": "a\nB\nc\nd"})
	if it.Op != "edit" || it.Diff == nil || len(it.Diff.Files) != 1 {
		t.Fatalf("%+v", it)
	}
	f := it.Diff.Files[0]
	if f.Path != "/a/b.go" || f.Kind != "modified" || f.Added != 2 || f.Removed != 1 {
		t.Fatalf("%+v", f)
	}
	want := []string{" a", "-b", "+B", " c", "+d"}
	if strings.Join(f.Lines, "|") != strings.Join(want, "|") {
		t.Fatalf("lines %q", f.Lines)
	}
	if it.Summary != "/a/b.go" || it.Path != "/a/b.go" || it.Lang != "go" {
		t.Fatalf("summary %q path %q lang %q", it.Summary, it.Path, it.Lang)
	}
	// OpenCode / camelCase names, and the input text is still capped while the diff is whole
	big := strings.Repeat("line\n", 3000)
	it = use("opencode", "edit", map[string]any{"filePath": "x.ts", "oldString": "", "newString": big})
	if it.Diff.Files[0].Added != 3000 || len(it.Diff.Files[0].Lines) != maxDiffFileLines || it.Diff.Files[0].More != 3000-maxDiffFileLines {
		t.Fatalf("cap: added %d lines %d more %d", it.Diff.Files[0].Added, len(it.Diff.Files[0].Lines), it.Diff.Files[0].More)
	}
}

func TestMultiEditAndWrite(t *testing.T) {
	it := use("claude", "MultiEdit", map[string]any{"file_path": "f.py", "edits": []any{
		map[string]any{"old_string": "x = 1", "new_string": "x = 2"},
		map[string]any{"old_string": "y", "new_string": "z"},
	}})
	f := it.Diff.Files[0]
	if f.Added != 2 || f.Removed != 2 || strings.Count(strings.Join(f.Lines, "\n"), "\n@") != 1 {
		t.Fatalf("%+v", f)
	}
	it = use("claude", "Write", map[string]any{"file_path": "/p/new.json", "content": "{\n  \"a\": 1\n}\n"})
	f = it.Diff.Files[0]
	if it.Op != "write" || f.Kind != "created" || f.Added != 3 || f.Removed != 0 || it.Lang != "json" {
		t.Fatalf("%+v lang %q", f, it.Lang)
	}
}

const beginPatch = "*** Begin Patch\n*** Update File: src/a.go\n@@ func main\n ctx\n-old\n+new\n*** Add File: src/b.txt\n+hello\n+world\n*** Delete File: gone.md\n*** Update File: m.go\n*** Move to: n.go\n@@\n-x\n+y\n*** End Patch"

func TestBeginPatch(t *testing.T) {
	for _, agent := range []string{"devin", "opencode"} {
		var in any = beginPatch // Devin sends the patch as the whole input
		tool := "apply_patch"
		if agent == "opencode" {
			in, tool = map[string]any{"patchText": beginPatch, "path": "src/a.go"}, "patch"
		}
		it := use(agent, tool, in)
		if it.Op != "edit" || it.Diff == nil || len(it.Diff.Files) != 4 || it.Diff.Truncated {
			t.Fatalf("%s: %+v", agent, it)
		}
		fs := it.Diff.Files
		if fs[0].Path != "src/a.go" || fs[0].Kind != "modified" || fs[0].Added != 1 || fs[0].Removed != 1 || fs[0].Lines[0] != "@func main" {
			t.Errorf("%s: file 0 %+v", agent, fs[0])
		}
		if fs[1].Kind != "created" || fs[1].Added != 2 || fs[2].Kind != "deleted" || fs[3].Kind != "moved" || fs[3].From != "m.go" || fs[3].Path != "n.go" {
			t.Errorf("%s: kinds %+v", agent, fs)
		}
		if it.Summary != "src/a.go (+3 more)" {
			t.Errorf("summary %q", it.Summary)
		}
	}
}

func TestUnifiedDiff(t *testing.T) {
	u := "diff --git a/x.go b/x.go\n--- a/x.go\n+++ b/x.go\n@@ -1,3 +1,3 @@ func f\n a\n-b\n+c\n d\n--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1 @@\n+hi\n"
	it := use("opencode", "patch", map[string]any{"patchText": u})
	if it.Diff == nil || len(it.Diff.Files) != 2 {
		t.Fatalf("%+v", it.Diff)
	}
	if f := it.Diff.Files[0]; f.Path != "x.go" || f.Added != 1 || f.Removed != 1 || f.Lines[0] != "@func f" {
		t.Errorf("%+v", f)
	}
	if f := it.Diff.Files[1]; f.Path != "new.txt" || f.Kind != "created" || f.Added != 1 {
		t.Errorf("%+v", f)
	}
}

func TestTruncatedInputsAreMarked(t *testing.T) {
	cut := beginPatch[:strings.Index(beginPatch, "*** Add File")] + "… [900 bytes truncated]"
	it := use("devin", "apply_patch", cut)
	if it.Diff == nil || !it.Diff.Truncated || !it.Truncated || len(it.Diff.Files) != 1 || it.Diff.Files[0].Added != 1 {
		t.Fatalf("%+v %+v", it, it.Diff)
	}
	for _, l := range it.Diff.Files[0].Lines {
		if strings.Contains(l, "truncated") {
			t.Fatalf("marker leaked into the diff: %q", l)
		}
	}
	// an OpenCode edit with a cut string field
	it = use("opencode", "edit", map[string]any{"filePath": "a", "oldString": "x", "newString": "yyyy… [5000 bytes truncated]"})
	if it.Diff == nil || !it.Diff.Truncated {
		t.Fatalf("%+v", it.Diff)
	}
	// a cut JSON string (the old machines' Devin run_subagent): the complete leading fields still give a summary
	it = use("devin", "run_subagent", `{"is_background":false,"profile":"w","title":"Add tests for strutil","task":"Create a long… [900 bytes truncated]`)
	if it.Op != "agent" || it.Summary != "Add tests for strutil" || !it.Truncated {
		t.Fatalf("%+v", it)
	}
	// unknown, unparseable text never crashes and keeps the plain input
	it = use("devin", "apply_patch", "just some words")
	if it.Op != "edit" || it.Diff != nil || it.Input != "just some words" {
		t.Fatalf("%+v", it)
	}
	if it = use("claude", "Edit", nil); it.Op != "edit" || it.Diff != nil {
		t.Fatalf("%+v", it)
	}
}

func TestTodos(t *testing.T) {
	in := map[string]any{"todos": []any{
		map[string]any{"content": "a", "status": "completed", "activeForm": "Doing a"},
		map[string]any{"content": "b", "status": "in_progress"},
		map[string]any{"content": "c", "status": "pending", "priority": "high"},
		map[string]any{"content": "d", "status": "cancelled"},
		map[string]any{"content": "e"},
	}}
	for _, p := range [][2]string{{"claude", "TodoWrite"}, {"devin", "todo_write"}, {"opencode", "todowrite"}} {
		it := use(p[0], p[1], in)
		if it.Op != "todo" || len(it.Todos) != 5 {
			t.Fatalf("%v: %+v", p, it)
		}
		got := ""
		for _, x := range it.Todos {
			got += x.Status[:1]
		}
		if got != "cipcp" {
			t.Errorf("%v: statuses %q", p, got)
		}
	}
}

func TestRunReadSearchSummaries(t *testing.T) {
	if it := use("claude", "Bash", map[string]any{"command": "go test ./...\necho hi", "description": "Run tests"}); it.Op != "run" || it.Command != "go test ./...\necho hi" || it.Summary != "go test ./..." {
		t.Errorf("%+v", it)
	}
	if it := use("claude", "REPL", map[string]any{"code": "const x = 1;\nawait y()", "description": "Check x"}); it.Op != "run" || it.Summary != "Check x" || !strings.HasPrefix(it.Command, "const x") {
		t.Errorf("%+v", it)
	}
	if it := use("claude", "REPL", map[string]any{"code": "await sh('ls')"}); it.Summary != "await sh('ls')" {
		t.Errorf("code-only REPL summary %q", it.Summary)
	}
	long := strings.Repeat("x", 5000)
	if it := use("devin", "exec", map[string]any{"command": long}); len([]rune(it.Command)) != maxCommand+1 {
		t.Errorf("command len %d", len([]rune(it.Command)))
	}
	if it := use("opencode", "read", map[string]any{"filePath": "/a/b.ts", "offset": float64(10), "limit": float64(50)}); it.Op != "read" || it.Summary != "/a/b.ts" || it.Path != "/a/b.ts" || it.Lang != "ts" || len(it.Args) != 2 {
		t.Errorf("%+v", it)
	}
	if it := use("claude", "Grep", map[string]any{"pattern": "foo", "path": "src", "-n": true}); it.Op != "search" || it.Summary != "foo" {
		t.Errorf("%+v", it)
	}
	if it := use("claude", "WebFetch", map[string]any{"url": "https://x.dev/a", "prompt": "summarize"}); it.Op != "fetch" || it.Summary != "https://x.dev/a" {
		t.Errorf("%+v", it)
	}
	if it := use("devin", "get_output", map[string]any{"shell_id": "sh1", "timeout": float64(5)}); it.Op != "other" || it.Label != "Read output" || it.Summary != "sh1" {
		t.Errorf("get_output: %+v", it)
	}
	if it := use("claude", "Poll", nil); it.Op != "other" || it.Label != "Waited" {
		t.Errorf("poll: %+v", it)
	}
	if it := use("claude", "Agent", map[string]any{"description": "Audit adapters", "prompt": "long", "subagent_type": "Explore"}); it.Op != "agent" || it.Summary != "Audit adapters" {
		t.Errorf("%+v", it)
	}
}

func TestSlashCommandAndAnsiResult(t *testing.T) {
	it := ToItemFor("claude", map[string]any{"id": "c1", "role": "user", "kind": "text", "text": "<command-name>/model</command-name><command-args>opus</command-args>"}, 0)
	if it.Op != "slash" || it.Text != "/model opus" {
		t.Fatalf("%+v", it)
	}
	if it := ToItemFor("claude", map[string]any{"id": "c2", "role": "user", "kind": "text", "text": "hello"}, 0); it.Op != "" {
		t.Fatalf("plain user row got op %q", it.Op)
	}
	r := ToItemFor("claude", map[string]any{"id": "r1", "role": "tool", "kind": "tool_result", "text": "\x1b[32mok\x1b[0m done", "ok": true}, 1)
	if !strings.Contains(r.HTML, "af2") || r.Text != "ok done" {
		t.Fatalf("%+v", r)
	}
}

func TestOldShapedRowsHaveNoNewFields(t *testing.T) {
	it := ToItem(map[string]any{"id": "x", "role": "tool", "kind": "tool_result", "text": "plain", "ok": true}, 0)
	if it.Op != "" || it.Diff != nil || it.Todos != nil || it.Command != "" || it.Args != nil || it.HTML != "" {
		t.Fatalf("%+v", it)
	}
}

func TestHighlightAndCodeBlock(t *testing.T) {
	h := Highlight("func main() {\n\t// hi\n\tx := \"a<b\" + 3\n}", "go")
	for _, w := range []string{`<span class="hljs-keyword">func</span>`, `hljs-title function_">main`, `hljs-comment">// hi`, `hljs-string">&#34;a&lt;b&#34;`, `hljs-number">3`} {
		if !strings.Contains(h, w) {
			t.Errorf("missing %q in %s", w, h)
		}
	}
	if j := Highlight(`{"a": [1, true, null]}`, "json"); !strings.Contains(j, `hljs-attr">&#34;a&#34;`) || !strings.Contains(j, "hljs-literal") {
		t.Errorf("json %s", j)
	}
	if y := Highlight("name: x\n- k: 1 # c", "yml"); !strings.Contains(y, `hljs-attr">name`) || !strings.Contains(y, `hljs-comment">`) {
		t.Errorf("yaml %s", y)
	}
	if d := Highlight("+a\n-b\n c", "diff"); !strings.Contains(d, "hljs-addition") || !strings.Contains(d, "hljs-deletion") {
		t.Errorf("diff %s", d)
	}
	if u := Highlight("<b>&", "no-such-lang"); u != "&lt;b&gt;&amp;" {
		t.Errorf("unknown lang must only be escaped: %s", u)
	}
	segs := RenderMarkdown("text\n\n```go\nvar x = 1\n```\n\n```\nplain <b>\n```", false)
	out := SegmentsHTML(segs)
	if !strings.Contains(out, `<div class="codeblk"><div class="code-head"><span>go</span><button type="button" class="copy">Copy</button></div><pre><code class="hljs language-go" data-lang="go">`) || !strings.Contains(out, "plain &lt;b&gt;") {
		t.Errorf("code block markup: %s", out)
	}
	if strings.Contains(out, "<script") {
		t.Errorf("unsafe: %s", out)
	}
}

// A machine may send a tool input up to 32 KB: what the hub keeps and forwards per row must stay small.
func TestBigInputsStayBounded(t *testing.T) {
	var sb strings.Builder
	for sb.Len() < 32*1024 {
		sb.WriteString("x\n")
	}
	for _, tool := range []string{"Write", "Edit"} {
		in := map[string]any{"file_path": "/work/app/big.txt", "content": sb.String(), "old_string": sb.String(), "new_string": "y\n" + sb.String()}
		it := use("claude", tool, in)
		b, _ := json.Marshal(it)
		if len(it.Input) > 4*maxToolText+64 || len(b) > 120*1024 {
			t.Errorf("%s: row is %d bytes (input %d)", tool, len(b), len(it.Input))
		}
		if it.Diff != nil && len(it.Diff.Files) > 0 {
			n := 0
			for _, f := range it.Diff.Files {
				n += len(f.Lines)
			}
			if n > maxDiffTotal {
				t.Errorf("%s: %d diff lines", tool, n)
			}
		}
	}
}
