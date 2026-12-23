package chat

import (
	"fmt"
	"regexp"
	"strings"
	"unicode/utf8"
)

// Diff is the structured form of an edit, write or patch tool call, built on the server from the call's input
// BEFORE the input text is capped, so the UI never parses JSON.
type Diff struct {
	Files     []DiffFile `json:"files"`
	Truncated bool       `json:"truncated,omitempty"` // the machine cut the input short: what is shown is not the whole change
	More      int        `json:"more,omitempty"`      // files not listed (over the cap)
}

// DiffFile is one file of a diff. Lines are prefixed: "+" added, "-" removed, " " context, "@" a hunk or a
// "N unchanged lines" marker (text after the "@").
type DiffFile struct {
	Path    string   `json:"path"`
	Kind    string   `json:"kind"`           // created | modified | deleted | moved
	From    string   `json:"from,omitempty"` // the old path of a moved file
	Added   int      `json:"added"`
	Removed int      `json:"removed"`
	Lines   []string `json:"lines,omitempty"`
	More    int      `json:"more,omitempty"` // lines not listed (over the per-file cap)
}

const (
	maxDiffFiles     = 40
	maxDiffFileLines = 400
	maxDiffTotal     = 2000
	maxDiffLineRunes = 500
	truncMarker      = "bytes truncated]"
)

func clipLine(s string) string {
	s = strings.TrimRight(s, "\r")
	if utf8.RuneCountInString(s) > maxDiffLineRunes {
		return string([]rune(s)[:maxDiffLineRunes]) + "…"
	}
	return s
}

func splitLines(s string) []string {
	if s == "" {
		return nil
	}
	return strings.Split(strings.TrimSuffix(s, "\n"), "\n")
}

// lineDiff is a line diff of old against new (LCS for small inputs, else all removed then all added), with long
// unchanged runs folded into an "@ N unchanged lines" marker.
func lineDiff(oldL, newL []string) []string {
	// common prefix / suffix
	p := 0
	for p < len(oldL) && p < len(newL) && oldL[p] == newL[p] {
		p++
	}
	s := 0
	for s < len(oldL)-p && s < len(newL)-p && oldL[len(oldL)-1-s] == newL[len(newL)-1-s] {
		s++
	}
	mo, mn := oldL[p:len(oldL)-s], newL[p:len(newL)-s]
	var mid []string
	if len(mo)*len(mn) <= 160000 {
		mid = lcsDiff(mo, mn)
	} else {
		for _, l := range mo {
			mid = append(mid, "-"+l)
		}
		for _, l := range mn {
			mid = append(mid, "+"+l)
		}
	}
	var out []string
	out = appendContext(out, oldL[:p], true)
	out = append(out, mid...)
	out = appendContext(out, oldL[len(oldL)-s:], false)
	return out
}

// appendContext adds unchanged lines, folding a long run (keeping the 3 lines next to the change).
func appendContext(out, ctx []string, before bool) []string {
	const keep = 3
	if len(ctx) > keep+1 {
		fold := len(ctx) - keep
		if before {
			out = append(out, fmt.Sprintf("@%d unchanged lines", fold))
			ctx = ctx[fold:]
		} else {
			for _, l := range ctx[:keep] {
				out = append(out, " "+l)
			}
			return append(out, fmt.Sprintf("@%d unchanged lines", fold))
		}
	}
	for _, l := range ctx {
		out = append(out, " "+l)
	}
	return out
}

func lcsDiff(a, b []string) []string {
	n, m := len(a), len(b)
	dp := make([][]int, n+1)
	for i := range dp {
		dp[i] = make([]int, m+1)
	}
	for i := n - 1; i >= 0; i-- {
		for j := m - 1; j >= 0; j-- {
			if a[i] == b[j] {
				dp[i][j] = dp[i+1][j+1] + 1
			} else {
				dp[i][j] = max(dp[i+1][j], dp[i][j+1])
			}
		}
	}
	var out []string
	i, j := 0, 0
	for i < n && j < m {
		switch {
		case a[i] == b[j]:
			out = append(out, " "+a[i])
			i++
			j++
		case dp[i+1][j] >= dp[i][j+1]:
			out = append(out, "-"+a[i])
			i++
		default:
			out = append(out, "+"+b[j])
			j++
		}
	}
	for ; i < n; i++ {
		out = append(out, "-"+a[i])
	}
	for ; j < m; j++ {
		out = append(out, "+"+b[j])
	}
	return out
}

// finishFile counts, clips and caps a file's lines.
func finishFile(f *DiffFile, lines []string) {
	for _, l := range lines {
		switch {
		case strings.HasPrefix(l, "+"):
			f.Added++
		case strings.HasPrefix(l, "-"):
			f.Removed++
		}
	}
	if len(lines) > maxDiffFileLines {
		f.More = len(lines) - maxDiffFileLines
		lines = lines[:maxDiffFileLines]
	}
	f.Lines = make([]string, len(lines))
	for i, l := range lines {
		f.Lines[i] = clipLine(l)
	}
}

// editDiff is the diff of replacing old with new in one file.
func editDiff(path string, pairs [][2]string) DiffFile {
	f := DiffFile{Path: path, Kind: "modified"}
	var lines []string
	for i, pr := range pairs {
		if i > 0 {
			lines = append(lines, "@")
		}
		lines = append(lines, lineDiff(splitLines(pr[0]), splitLines(pr[1]))...)
	}
	finishFile(&f, lines)
	return f
}

// writeDiff is a whole file written: every line added.
func writeDiff(path, content string) DiffFile {
	f := DiffFile{Path: path, Kind: "created"}
	var lines []string
	for _, l := range splitLines(content) {
		lines = append(lines, "+"+l)
	}
	finishFile(&f, lines)
	return f
}

var (
	truncTail  = regexp.MustCompile(`(?s)…? ?\[\d+ bytes truncated\]\s*$`)
	hunkHeader = regexp.MustCompile(`^@@ -\d+(?:,\d+)? \+\d+(?:,\d+)? @@ ?(.*)$`)
)

// stripTruncation removes the machine's "… [N bytes truncated]" tail and says whether there was one.
func stripTruncation(s string) (string, bool) {
	if !strings.Contains(s, truncMarker) {
		return s, false
	}
	return truncTail.ReplaceAllString(s, ""), true
}

// parsePatch reads the "*** Begin Patch" format (Devin, OpenCode, Codex) or a unified diff. ok is false when the
// text is neither.
func parsePatch(text string) (files []DiffFile, ok bool) {
	if strings.Contains(text, "*** Begin Patch") || strings.Contains(text, "*** Update File:") || strings.Contains(text, "*** Add File:") || strings.Contains(text, "*** Delete File:") {
		return parseBeginPatch(text), true
	}
	if strings.HasPrefix(text, "diff --git") || strings.HasPrefix(text, "--- ") || strings.Contains(text, "\n+++ ") && strings.Contains(text, "\n@@ ") {
		return parseUnified(text), true
	}
	return nil, false
}

func parseBeginPatch(text string) []DiffFile {
	var files []DiffFile
	var cur *DiffFile
	var lines []string
	flush := func() {
		if cur != nil {
			finishFile(cur, lines)
			files = append(files, *cur)
		}
		cur, lines = nil, nil
	}
	for _, raw := range strings.Split(strings.ReplaceAll(text, "\r\n", "\n"), "\n") {
		switch {
		case strings.HasPrefix(raw, "*** Update File: "):
			flush()
			cur = &DiffFile{Path: strings.TrimSpace(raw[len("*** Update File: "):]), Kind: "modified"}
		case strings.HasPrefix(raw, "*** Add File: "):
			flush()
			cur = &DiffFile{Path: strings.TrimSpace(raw[len("*** Add File: "):]), Kind: "created"}
		case strings.HasPrefix(raw, "*** Delete File: "):
			flush()
			cur = &DiffFile{Path: strings.TrimSpace(raw[len("*** Delete File: "):]), Kind: "deleted"}
		case strings.HasPrefix(raw, "*** Move to: ") && cur != nil:
			cur.From, cur.Path, cur.Kind = cur.Path, strings.TrimSpace(raw[len("*** Move to: "):]), "moved"
		case cur == nil, strings.HasPrefix(raw, "*** "):
		case strings.HasPrefix(raw, "@@"):
			lines = append(lines, "@"+strings.TrimSpace(strings.TrimPrefix(raw, "@@")))
		case strings.HasPrefix(raw, "+"), strings.HasPrefix(raw, "-"), strings.HasPrefix(raw, " "):
			lines = append(lines, raw)
		case raw == "":
			lines = append(lines, " ")
		}
	}
	flush()
	// a trailing blank context line from the final newline is noise
	for i := range files {
		if n := len(files[i].Lines); n > 0 && files[i].Lines[n-1] == " " {
			files[i].Lines = files[i].Lines[:n-1]
		}
	}
	return files
}

func parseUnified(text string) []DiffFile {
	var files []DiffFile
	var cur *DiffFile
	var lines []string
	var oldPath string
	flush := func() {
		if cur != nil {
			finishFile(cur, lines)
			files = append(files, *cur)
		}
		cur, lines = nil, nil
	}
	clean := func(p string) string {
		p = strings.TrimSpace(strings.SplitN(p, "\t", 2)[0])
		return strings.TrimPrefix(strings.TrimPrefix(p, "a/"), "b/")
	}
	src := strings.Split(strings.ReplaceAll(text, "\r\n", "\n"), "\n")
	for i := 0; i < len(src); i++ {
		raw := src[i]
		switch {
		case strings.HasPrefix(raw, "diff --git"):
			flush()
			oldPath = ""
		case strings.HasPrefix(raw, "--- ") && i+1 < len(src) && strings.HasPrefix(src[i+1], "+++ "):
			flush()
			oldPath = clean(raw[4:])
			np := clean(src[i+1][4:])
			i++
			f := DiffFile{Path: np, Kind: "modified"}
			switch {
			case oldPath == "/dev/null":
				f.Kind = "created"
			case np == "/dev/null":
				f.Kind, f.Path = "deleted", oldPath
			case oldPath != "" && oldPath != np:
				f.Kind, f.From = "moved", oldPath
			}
			cur = &f
		case cur == nil:
		case hunkHeader.MatchString(raw):
			lines = append(lines, "@"+hunkHeader.FindStringSubmatch(raw)[1])
		case strings.HasPrefix(raw, "+"), strings.HasPrefix(raw, "-"), strings.HasPrefix(raw, " "):
			lines = append(lines, raw)
		}
	}
	flush()
	return files
}

// capDiff applies the file-count and total-size caps.
func capDiff(d *Diff) {
	if len(d.Files) > maxDiffFiles {
		d.More = len(d.Files) - maxDiffFiles
		d.Files = d.Files[:maxDiffFiles]
	}
	total := 0
	for i := range d.Files {
		f := &d.Files[i]
		if total+len(f.Lines) > maxDiffTotal {
			keep := max(0, maxDiffTotal-total)
			f.More += len(f.Lines) - keep
			f.Lines = f.Lines[:keep]
		}
		total += len(f.Lines)
	}
}
