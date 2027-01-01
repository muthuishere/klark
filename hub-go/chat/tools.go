package chat

import (
	"encoding/json"
	"fmt"
	"path"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"unicode/utf8"
)

// The per-agent tool table: each agent names its tools differently, and this is the one place that maps them to a
// canonical operation. Everything the UI draws for a tool call is keyed by Op, so a new agent only needs a table
// here (and its reader on the machine), never a new case in TypeScript.
//
//	op: run | read | edit | write | search | fetch | todo | agent | other
//
// Names are matched case-insensitively. An unknown tool is "other" and still renders (its name, a best-effort
// summary and its arguments as a key/value list).

type toolSpec struct{ op, label string }

func t(op string, label ...string) toolSpec {
	s := toolSpec{op: op}
	if len(label) > 0 {
		s.label = label[0]
	}
	return s
}

var opTables = map[string]map[string]toolSpec{
	"claude": {
		"bash": t("run"), "repl": t("run"), "bashoutput": t("other", "Read output"), "killshell": t("other", "Stopped shell"), "killbash": t("other", "Stopped shell"),
		"read": t("read"), "notebookread": t("read"),
		"edit": t("edit"), "multiedit": t("edit"), "notebookedit": t("edit"), "write": t("write"),
		"grep": t("search"), "glob": t("search"), "websearch": t("search"), "webfetch": t("fetch"), "toolsearch": t("search"),
		"task": t("agent"), "agent": t("agent"), "todowrite": t("todo"),
		"poll": t("other", "Waited"), "skill": t("other", "Skill"), "askuserquestion": t("other", "Asked"), "exitplanmode": t("other", "Plan"),
		"taskcreate": t("other", "Task"), "taskupdate": t("other", "Task"), "taskget": t("other", "Task"), "tasklist": t("other", "Task"),
		"taskstop": t("other", "Task"), "taskoutput": t("other", "Task output"),
		"sendmessage": t("other", "Messaged"), "listagents": t("other", "Listed agents"),
	},
	"devin": {
		"exec": t("run"), "bash": t("run"), "get_output": t("other", "Read output"), "bash_output": t("other", "Read output"), "kill_shell": t("other", "Stopped shell"),
		"read": t("read"), "view_image": t("read"), "write": t("write"), "edit": t("edit"), "apply_patch": t("edit"),
		"grep": t("search"), "find_file_by_name": t("search"), "web_search": t("search"), "tool_search": t("search"), "webfetch": t("fetch"),
		"todo_write": t("todo"), "run_subagent": t("agent"), "read_subagent": t("other", "Read subagent"),
		"skill": t("other", "Skill"), "ask_user_question": t("other", "Asked"),
		"mcp_call_tool": t("other", "MCP"), "mcp_list_tools": t("other", "MCP tools"), "mcp_list_servers": t("other", "MCP servers"),
	},
	// OpenCode's names after src/transcript_cmd/opencode.rs canonical_tool: bash -> shell, task -> subagent, apply_patch -> patch.
	"opencode": {
		"shell": t("run"), "execute": t("run"), "read": t("read"), "write": t("write"), "edit": t("edit"), "patch": t("edit"),
		"grep": t("search"), "glob": t("search"), "websearch": t("search"), "webfetch": t("fetch"),
		"todowrite": t("todo"), "subagent": t("agent"),
		"skill": t("other", "Skill"), "question": t("other", "Asked"), "submit_output": t("other", "Submitted"), "memory": t("other", "Memory"),
	},
}

// agy's own tools; the rest arrive under OpenCode's names (src/transcript_cmd/agy.rs tool_call).
func init() {
	for name, label := range map[string]string{"manage_task": "Checked task", "schedule": "Timer", "generate_image": "Generated image", "manage_subagents": "Checked agents"} {
		anyOps[name] = t("other", label)
	}
}

// anyOps is every table merged, for rows whose agent is unknown (first table wins).
var anyOps = func() map[string]toolSpec {
	m := map[string]toolSpec{}
	for _, a := range []string{"claude", "devin", "opencode"} {
		for k, v := range opTables[a] {
			if _, ok := m[k]; !ok {
				m[k] = v
			}
		}
	}
	return m
}()

// agentKey normalises the machine's agent name.
func agentTableKey(agent string) string {
	a := strings.ToLower(agent)
	switch {
	case strings.Contains(a, "claude"):
		return "claude"
	case strings.Contains(a, "devin"):
		return "devin"
	case strings.Contains(a, "opencode"):
		return "opencode"
	}
	return ""
}

// ToolOp is the canonical operation of an agent's tool, and the label used when the op is "other".
func ToolOp(agent, tool string) (op, label string) {
	n := strings.ToLower(tool)
	if sp, ok := opTables[agentTableKey(agent)][n]; ok {
		return sp.op, sp.label
	}
	if sp, ok := anyOps[n]; ok {
		return sp.op, sp.label
	}
	if strings.HasPrefix(n, "mcp__") { // Claude's MCP tools: mcp__server__tool
		parts := strings.SplitN(tool, "__", 3)
		return "other", parts[len(parts)-1]
	}
	return "other", tool
}

// Todo is one entry of a todo list, status normalised to pending | in_progress | completed.
type Todo struct {
	Content string `json:"content"`
	Status  string `json:"status"`
}

// Arg is one input field shown as a key/value row (instead of escaped JSON).
type Arg struct {
	K string `json:"k"`
	V string `json:"v"`
}

// Question is one question an agent asked with its ask tool.
type Question struct {
	Question string   `json:"question"`
	Header   string   `json:"header,omitempty"`
	Options  []string `json:"options"`
	Multi    bool     `json:"multi,omitempty"`
}

// questionsOf reads input shaped {questions:[{question, header?, options}]}, whatever the tool is called.
func questionsOf(ti toolInput) []Question {
	list, _ := ti.m["questions"].([]any)
	if s, ok := ti.m["questions"].(string); ok {
		_ = json.Unmarshal([]byte(s), &list)
	}
	var out []Question
	for _, x := range list {
		m, _ := x.(map[string]any)
		e := toolInput{m: m}
		opts, ok := m["options"].([]any)
		if e.str("question") == "" || !ok {
			continue
		}
		q := Question{Question: clipRunes(e.str("question"), maxCommand), Header: e.str("header"), Options: []string{},
			Multi: boolOf(m["is_multi_select"]) || boolOf(m["multiSelect"]) || boolOf(m["multiple"])}
		for _, o := range opts {
			label := strOf(o)
			if om, ok := o.(map[string]any); ok {
				label = strOf(om["label"])
			}
			if label != "" {
				q.Options = append(q.Options, clipRunes(label, maxArgV))
			}
		}
		out = append(out, q)
	}
	return out
}

const (
	maxCommand = 2000
	maxArgV    = 300
	maxArgs    = 12
)

var lenientField = regexp.MustCompile(`"([A-Za-z_][\w-]*)"\s*:\s*"((?:[^"\\]|\\.)*)"`)

// toolInput is a tool call's input: a parsed object, or (when the machine sent a string) the object parsed from it,
// or the leading fields of a JSON string that was cut short, or the plain text (a patch).
type toolInput struct {
	m         map[string]any
	raw       string
	truncated bool
}

func parseInput(input any) toolInput {
	switch v := input.(type) {
	case map[string]any:
		ti := toolInput{m: v}
		for _, x := range v {
			if s, ok := x.(string); ok && truncTail.MatchString(s) {
				ti.truncated = true
			}
		}
		return ti
	case string:
		ti := toolInput{raw: v, truncated: truncTail.MatchString(v)}
		if strings.HasPrefix(strings.TrimSpace(v), "{") {
			var m map[string]any
			if json.Unmarshal([]byte(v), &m) == nil {
				return parseInput(m)
			}
			// cut-off JSON: take the string fields that are complete
			m = map[string]any{}
			for _, f := range lenientField.FindAllStringSubmatch(v, -1) {
				if s, err := strconv.Unquote(`"` + f[2] + `"`); err == nil {
					m[f[1]] = s
				}
			}
			ti.m = m
		}
		return ti
	}
	return toolInput{}
}

func (ti toolInput) str(keys ...string) string {
	for _, k := range keys {
		if s, _ := ti.m[k].(string); strings.TrimSpace(s) != "" {
			return s
		}
	}
	return ""
}

func clipRunes(s string, n int) string {
	if utf8.RuneCountInString(s) <= n {
		return s
	}
	return string([]rune(s)[:n]) + "…"
}

func firstLine(s string) string {
	for _, l := range strings.Split(s, "\n") {
		if l = strings.TrimSpace(l); l != "" {
			return l
		}
	}
	return ""
}

var (
	pathKeys = []string{"file_path", "filePath", "path", "notebook_path", "file", "filename"}
	oldKeys  = []string{"old_string", "oldString", "old_str", "old_text", "oldText", "old"}
	newKeys  = []string{"new_string", "newString", "new_str", "new_text", "newText", "new", "new_source"}
	patchKey = []string{"patchText", "patch", "diff", "input"}
)

func isPatchText(s string) bool {
	_, ok := parsePatch(s)
	return ok
}

// editFiles builds the diff for an edit-like call from whichever shape it has.
func (ti toolInput) editFiles() (files []DiffFile, trunc bool) {
	p := ti.str(pathKeys...)
	// a patch: the whole input, or a patch field
	text := ti.raw
	if ti.m != nil {
		text = ti.str(patchKey...)
	}
	if text != "" && !strings.HasPrefix(strings.TrimSpace(text), "{") {
		body, cut := stripTruncation(text)
		if fs, ok := parsePatch(body); ok {
			return fs, cut || ti.truncated
		}
	}
	// MultiEdit
	if edits, ok := ti.m["edits"].([]any); ok && p != "" {
		var pairs [][2]string
		for _, e := range edits {
			if em, ok := e.(map[string]any); ok {
				e := toolInput{m: em}
				pairs = append(pairs, [2]string{e.str(oldKeys...), e.str(newKeys...)})
			}
		}
		return []DiffFile{editDiff(p, pairs)}, ti.truncated
	}
	_, hasOld := firstKey(ti.m, oldKeys)
	_, hasNew := firstKey(ti.m, newKeys)
	if p != "" && (hasOld || hasNew) {
		o, n := ti.str(oldKeys...), ti.str(newKeys...)
		o, c1 := stripTruncation(o)
		n, c2 := stripTruncation(n)
		return []DiffFile{editDiff(p, [][2]string{{o, n}})}, ti.truncated || c1 || c2
	}
	return nil, false
}

func firstKey(m map[string]any, keys []string) (string, bool) {
	for _, k := range keys {
		if _, ok := m[k]; ok {
			return k, true
		}
	}
	return "", false
}

var langByExt = map[string]string{
	".go": "go", ".js": "js", ".mjs": "js", ".cjs": "js", ".jsx": "js", ".ts": "ts", ".tsx": "tsx", ".py": "python", ".rs": "rust",
	".sh": "bash", ".bash": "bash", ".zsh": "bash", ".json": "json", ".yaml": "yaml", ".yml": "yaml", ".toml": "toml", ".css": "css",
	".scss": "scss", ".html": "html", ".xml": "xml", ".sql": "sql", ".md": "markdown", ".java": "java", ".kt": "kotlin", ".c": "c",
	".h": "c", ".cpp": "cpp", ".cs": "csharp", ".rb": "ruby", ".php": "php", ".swift": "swift", ".diff": "diff", ".patch": "diff",
	".mod": "go", ".txt": "", ".ini": "ini", ".conf": "ini",
}

// LangForPath is the highlight language hint for a file path ("" when unknown).
func LangForPath(p string) string {
	base := strings.ToLower(path.Base(p))
	if base == "dockerfile" || base == "makefile" {
		return "bash"
	}
	return langByExt[strings.ToLower(path.Ext(p))]
}

func normStatus(s string) string {
	switch strings.ToLower(strings.TrimSpace(s)) {
	case "completed", "complete", "done", "finished", "cancelled", "canceled":
		return "completed"
	case "in_progress", "in-progress", "inprogress", "active", "running", "doing":
		return "in_progress"
	}
	return "pending"
}

func todosOf(ti toolInput) []Todo {
	list, _ := ti.m["todos"].([]any)
	var out []Todo
	for _, x := range list {
		switch v := x.(type) {
		case map[string]any:
			e := toolInput{m: v}
			if c := e.str("content", "text", "title", "task", "subject", "activeForm"); c != "" {
				out = append(out, Todo{Content: clipRunes(c, 300), Status: normStatus(e.str("status", "state"))})
			}
		case string:
			out = append(out, Todo{Content: clipRunes(v, 300), Status: "pending"})
		}
	}
	return out
}

// argsOf lists the input's fields as key/value rows (strings clipped, nested values compact JSON), skipping keys
// the row already shows.
func argsOf(ti toolInput, skip ...string) []Arg {
	if len(ti.m) == 0 {
		return nil
	}
	skipSet := map[string]bool{}
	for _, k := range skip {
		skipSet[k] = true
	}
	keys := make([]string, 0, len(ti.m))
	for k := range ti.m {
		if !skipSet[k] {
			keys = append(keys, k)
		}
	}
	sort.Strings(keys)
	var out []Arg
	for _, k := range keys {
		var v string
		switch x := ti.m[k].(type) {
		case nil:
			continue
		case string:
			v = strings.TrimSpace(x)
			if v == "" {
				continue
			}
		case float64:
			v = strconv.FormatFloat(x, 'f', -1, 64)
		case bool:
			v = strconv.FormatBool(x)
		default:
			b, _ := json.Marshal(x)
			v = string(b)
		}
		out = append(out, Arg{K: k, V: clipRunes(v, maxArgV)})
		if len(out) >= maxArgs {
			break
		}
	}
	return out
}

func joinSummary(first string, more int) string {
	if more > 0 {
		return fmt.Sprintf("%s (+%d more)", first, more)
	}
	return first
}

// applyTool fills the structured fields of a tool_use row from its (uncapped) input.
func (it *Item) applyTool(agent string, input any) {
	op, label := ToolOp(agent, it.Tool)
	it.Op = op
	ti := parseInput(input)
	if ti.truncated {
		it.Truncated = true
	}
	it.Questions = questionsOf(ti)
	summary := ""
	switch op {
	case "run":
		cmd := ti.str("command", "cmd", "script")
		code := ti.str("code")
		if cmd == "" && code != "" {
			cmd = code
		}
		if cmd == "" && ti.m == nil && ti.raw != "" {
			cmd = ti.raw
		}
		cmd, _ = stripTruncation(cmd)
		it.Command = clipRunes(strings.TrimSpace(cmd), maxCommand)
		summary = firstLine(cmd)
		if code != "" && ti.str("command", "cmd") == "" {
			if d := ti.str("description"); d != "" {
				summary = d
			}
		}
	case "read":
		it.Path = ti.str(pathKeys...)
		summary = it.Path
		it.Lang = LangForPath(it.Path)
		it.Args = argsOf(ti, pathKeys...)
	case "edit", "write":
		var files []DiffFile
		trunc := false
		if op == "write" {
			p := ti.str(pathKeys...)
			content, cut := stripTruncation(ti.str("content", "file_text", "text", "contents"))
			if p != "" {
				files, trunc = []DiffFile{writeDiff(p, content)}, cut || ti.truncated
				it.Lang = LangForPath(p)
			}
		} else {
			files, trunc = ti.editFiles()
			if len(files) == 0 && ti.str("new_source") != "" { // NotebookEdit
				files = []DiffFile{writeDiff(ti.str(pathKeys...), ti.str("new_source"))}
				files[0].Kind = "modified"
			}
		}
		if len(files) > 0 {
			d := &Diff{Files: files, Truncated: trunc}
			capDiff(d)
			it.Diff = d
			it.Path = files[0].Path
			summary = joinSummary(files[0].Path, len(files)-1)
			if it.Lang == "" {
				it.Lang = LangForPath(it.Path)
			}
		} else {
			summary = ti.str(pathKeys...)
			it.Args = argsOf(ti, "content", "old_string", "new_string", "oldString", "newString", "patchText", "patch")
		}
	case "search":
		summary = ti.str("pattern", "query", "q", "name")
		if summary == "" {
			summary = ti.str(pathKeys...)
		}
		it.Args = argsOf(ti, "pattern", "query")
	case "fetch":
		summary = ti.str("url")
		it.Args = argsOf(ti, "url")
	case "todo":
		it.Todos = todosOf(ti)
	case "agent":
		summary = firstLine(ti.str("description", "title", "task", "prompt", "name"))
		it.Args = argsOf(ti, "description", "title")
	default:
		it.Label = label
		summary = firstLine(ti.str("description", "title", "skill", "name", "id", "shell_id", "agent_id", "tool_name", "query", "subject", "task", "summary", "to"))
		if summary == "" {
			if qs, ok := ti.m["questions"].([]any); ok && len(qs) > 0 {
				if q, ok := qs[0].(map[string]any); ok {
					summary = firstLine(toolInput{m: q}.str("question", "header"))
				}
			}
		}
		if summary == "" {
			summary = summarize(ti.m)
		}
		it.Args = argsOf(ti)
	}
	if summary == "" && op != "todo" {
		summary = summarize(ti.m)
	}
	summary = strings.TrimSpace(strings.NewReplacer("\r\n", " ", "\n", " ", "\r", " ").Replace(summary))
	it.Summary = clipRunes(summary, 200)
}
