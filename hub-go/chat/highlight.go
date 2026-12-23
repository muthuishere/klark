package chat

import (
	"html"
	"strings"
	"unicode"
)

// A small server-side syntax highlighter: it tokenizes comments, strings, numbers, keywords and a few structural
// things, and emits highlight.js class names (hljs-keyword, hljs-string ...) that the UI's style.css already themes.
// It is not a parser: unknown languages come back escaped and unhighlighted. It adds no dependency.

type hlLang struct {
	kw, lit, typ map[string]bool
	line         []string
	block        [2]string
	quotes       string // string delimiters
	triple       bool   // python-style triple quotes
	fnKw         map[string]bool
	fold         bool // case-insensitive keywords (sql)
	dollar       bool // $var is a variable (shell)
}

func words(s string) map[string]bool {
	m := map[string]bool{}
	for _, w := range strings.Fields(s) {
		m[w] = true
	}
	return m
}

var hlLangs = map[string]*hlLang{
	"go": {kw: words("break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var"),
		lit: words("true false nil iota"), typ: words("string int int8 int16 int32 int64 uint uint8 uint16 uint32 uint64 uintptr byte rune float32 float64 bool error any complex64 complex128"),
		line: []string{"//"}, block: [2]string{"/*", "*/"}, quotes: "\"'`", fnKw: words("func")},
	"js": {kw: words("async await break case catch class const continue debugger default delete do else export extends finally for from function if import in instanceof let new of return static super switch this throw try typeof var void while with yield interface type enum implements public private protected readonly as namespace declare abstract"),
		lit: words("true false null undefined NaN Infinity"), typ: words("string number boolean any unknown never object void"),
		line: []string{"//"}, block: [2]string{"/*", "*/"}, quotes: "\"'`", fnKw: words("function")},
	"py": {kw: words("and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield match case"),
		lit: words("True False None self cls"), typ: words("int str float bool list dict set tuple bytes object"),
		line: []string{"#"}, quotes: "\"'", triple: true, fnKw: words("def class")},
	"rs": {kw: words("as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait type unsafe use where while"),
		lit: words("true false None Some Ok Err"), typ: words("i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str String Vec Option Result Box"),
		line: []string{"//"}, block: [2]string{"/*", "*/"}, quotes: "\"", fnKw: words("fn")},
	"c": {kw: words("auto break case catch char class const constexpr continue default delete do double else enum explicit extern final float for friend goto if inline int interface long namespace new operator override package private protected public register return short signed sizeof static struct switch template this throw throws try typedef typename union unsigned using virtual void volatile while import abstract extends implements instanceof synchronized var val fun when object string bool func let guard where foreach foreach in is as base readonly sealed partial async await yield record"),
		lit: words("true false null nullptr NULL nil None"), typ: words("int long short char float double void bool byte string var String Integer Boolean List Map"),
		line: []string{"//"}, block: [2]string{"/*", "*/"}, quotes: "\"'"},
	"sh": {kw: words("if then else elif fi for while until do done case esac in function select return exit break continue local export readonly declare set unset source alias eval exec trap shift cd echo printf test"),
		lit: words("true false"), line: []string{"#"}, quotes: "\"'`", dollar: true},
	"sql": {kw: words("select from where and or not in is null as join left right inner outer full cross on group by order having limit offset insert into values update set delete create table alter drop index view primary key foreign references unique default distinct union all case when then else end exists between like ilike returning with begin commit rollback grant revoke if"),
		lit: words("true false null"), typ: words("int integer bigint smallint text varchar char boolean bool timestamp timestamptz date time json jsonb uuid serial numeric decimal real float"),
		line: []string{"--"}, block: [2]string{"/*", "*/"}, quotes: "'\"", fold: true},
	"json": {lit: words("true false null"), quotes: "\""},
	"yaml": {lit: words("true false null yes no on off"), line: []string{"#"}, quotes: "\"'"},
	"toml": {lit: words("true false"), line: []string{"#"}, quotes: "\"'"},
	"css":  {kw: words("important"), block: [2]string{"/*", "*/"}, quotes: "\"'"},
	"html": {block: [2]string{"<!--", "-->"}, quotes: "\"'"},
}

var hlAlias = map[string]string{
	"golang": "go", "javascript": "js", "jsx": "js", "mjs": "js", "cjs": "js", "ts": "js", "typescript": "js", "tsx": "js",
	"python": "py", "python3": "py", "rust": "rs", "bash": "sh", "zsh": "sh", "shell": "sh", "console": "sh", "fish": "sh", "sh": "sh",
	"java": "c", "kotlin": "c", "kt": "c", "cs": "c", "csharp": "c", "cpp": "c", "c++": "c", "cc": "c", "h": "c", "hpp": "c", "swift": "c",
	"php": "c", "scala": "c", "dart": "c", "objc": "c", "jsonc": "json", "json5": "json", "yml": "yaml", "ini": "toml", "conf": "toml",
	"scss": "css", "less": "css", "xml": "html", "svg": "html", "vue": "html", "svelte": "html", "postgres": "sql", "postgresql": "sql",
	"mysql": "sql", "sqlite": "sql", "patch": "diff", "go.mod": "go", "dockerfile": "sh", "makefile": "sh", "rb": "py", "ruby": "py",
}

// HighlightLang is the canonical highlighter language for a fence info string or a file extension ("" when unknown).
func HighlightLang(lang string) string {
	l := strings.ToLower(strings.TrimSpace(lang))
	if i := strings.IndexAny(l, " {\t"); i > 0 {
		l = l[:i]
	}
	if a, ok := hlAlias[l]; ok {
		l = a
	}
	if _, ok := hlLangs[l]; ok || l == "diff" {
		return l
	}
	return ""
}

func span(sb *strings.Builder, class, text string) {
	sb.WriteString("<span class=\"hljs-" + class + "\">" + html.EscapeString(text) + "</span>")
}

// Highlight returns escaped HTML for code with hljs-* spans, or just the escaped text for an unknown language.
func Highlight(code, lang string) string {
	l := HighlightLang(lang)
	if l == "" || len(code) > 60000 {
		return html.EscapeString(code)
	}
	switch l {
	case "diff":
		return highlightDiff(code)
	case "json":
		return highlightKeyed(code, hlLangs["json"], '"')
	case "yaml", "toml":
		return highlightKeyed(code, hlLangs[l], 0)
	case "html":
		return highlightMarkup(code)
	}
	return highlightGeneric(code, hlLangs[l])
}

func highlightDiff(code string) string {
	var sb strings.Builder
	for i, ln := range strings.Split(code, "\n") {
		if i > 0 {
			sb.WriteByte('\n')
		}
		switch {
		case strings.HasPrefix(ln, "+++") || strings.HasPrefix(ln, "---") || strings.HasPrefix(ln, "@@") || strings.HasPrefix(ln, "diff "):
			span(&sb, "meta", ln)
		case strings.HasPrefix(ln, "+"):
			span(&sb, "addition", ln)
		case strings.HasPrefix(ln, "-"):
			span(&sb, "deletion", ln)
		default:
			sb.WriteString(html.EscapeString(ln))
		}
	}
	return sb.String()
}

func isIdentStart(r rune) bool { return r == '_' || r == '$' || unicode.IsLetter(r) }
func isIdent(r rune) bool      { return r == '_' || r == '$' || unicode.IsLetter(r) || unicode.IsDigit(r) }

// scanString returns the end index (exclusive) of the string starting at i (rs[i] is the quote).
func scanString(rs []rune, i int, triple bool) int {
	q := rs[i]
	if triple && i+2 < len(rs) && rs[i+1] == q && rs[i+2] == q {
		for j := i + 3; j+2 < len(rs); j++ {
			if rs[j] == '\\' {
				j++
				continue
			}
			if rs[j] == q && rs[j+1] == q && rs[j+2] == q {
				return j + 3
			}
		}
		return len(rs)
	}
	for j := i + 1; j < len(rs); j++ {
		switch {
		case rs[j] == '\\':
			j++
		case rs[j] == q:
			return j + 1
		case rs[j] == '\n' && q != '`':
			return j
		}
	}
	return len(rs)
}

func hasPrefixAt(rs []rune, i int, p string) bool {
	pr := []rune(p)
	if i+len(pr) > len(rs) {
		return false
	}
	for k, c := range pr {
		if rs[i+k] != c {
			return false
		}
	}
	return true
}

func highlightGeneric(code string, L *hlLang) string {
	rs := []rune(code)
	var sb strings.Builder
	prevKw := false // previous word was a function-introducing keyword
	for i := 0; i < len(rs); {
		c := rs[i]
		// comments
		cmt := false
		for _, lc := range L.line {
			if hasPrefixAt(rs, i, lc) && !(lc == "#" && L.dollar && i > 0 && rs[i-1] == '$') {
				j := i
				for j < len(rs) && rs[j] != '\n' {
					j++
				}
				span(&sb, "comment", string(rs[i:j]))
				i, cmt = j, true
				break
			}
		}
		if cmt {
			continue
		}
		if L.block[0] != "" && hasPrefixAt(rs, i, L.block[0]) {
			j := i + len(L.block[0])
			for j < len(rs) && !hasPrefixAt(rs, j, L.block[1]) {
				j++
			}
			j = min(len(rs), j+len(L.block[1]))
			span(&sb, "comment", string(rs[i:j]))
			i = j
			continue
		}
		switch {
		case strings.ContainsRune(L.quotes, c):
			j := scanString(rs, i, L.triple)
			span(&sb, "string", string(rs[i:j]))
			i = j
		case unicode.IsDigit(c) || (c == '.' && i+1 < len(rs) && unicode.IsDigit(rs[i+1]) && (i == 0 || !isIdent(rs[i-1]))):
			j := i + 1
			for j < len(rs) && (isIdent(rs[j]) || rs[j] == '.') {
				j++
			}
			if i > 0 && isIdent(rs[i-1]) {
				sb.WriteString(html.EscapeString(string(rs[i:j])))
			} else {
				span(&sb, "number", string(rs[i:j]))
			}
			i = j
		case L.dollar && c == '$' && i+1 < len(rs) && (isIdentStart(rs[i+1]) || rs[i+1] == '{' || rs[i+1] == '('):
			j := i + 1
			if rs[j] == '{' || rs[j] == '(' {
				open, cl := rs[j], rune('}')
				if open == '(' {
					cl = ')'
				}
				for j < len(rs) && rs[j] != cl && rs[j] != '\n' {
					j++
				}
				j = min(len(rs), j+1)
			} else {
				for j < len(rs) && isIdent(rs[j]) {
					j++
				}
			}
			span(&sb, "variable", string(rs[i:j]))
			i = j
		case isIdentStart(c):
			j := i + 1
			for j < len(rs) && isIdent(rs[j]) {
				j++
			}
			w := string(rs[i:j])
			key := w
			if L.fold {
				key = strings.ToLower(w)
			}
			switch {
			case prevKw && !L.kw[key]:
				span(&sb, "title function_", w)
				prevKw = false
			case L.kw[key]:
				span(&sb, "keyword", w)
				prevKw = L.fnKw[key]
			case L.lit[key]:
				span(&sb, "literal", w)
				prevKw = false
			case L.typ[key]:
				span(&sb, "type", w)
				prevKw = false
			default:
				sb.WriteString(html.EscapeString(w))
				prevKw = false
			}
			i = j
		default:
			if !unicode.IsSpace(c) && c != '(' {
				prevKw = false
			}
			sb.WriteString(html.EscapeString(string(c)))
			i++
		}
	}
	return sb.String()
}

// highlightKeyed handles JSON (quote = '"') and YAML/TOML (quote = 0): strings that are keys get hljs-attr.
func highlightKeyed(code string, L *hlLang, quote rune) string {
	rs := []rune(code)
	var sb strings.Builder
	lineStart := true
	for i := 0; i < len(rs); {
		c := rs[i]
		switch {
		case c == '\n':
			sb.WriteByte('\n')
			i++
			lineStart = true
			continue
		case c == '#' && quote == 0:
			j := i
			for j < len(rs) && rs[j] != '\n' {
				j++
			}
			span(&sb, "comment", string(rs[i:j]))
			i = j
		case strings.ContainsRune(L.quotes, c):
			j := scanString(rs, i, false)
			k := j
			for k < len(rs) && (rs[k] == ' ' || rs[k] == '\t') {
				k++
			}
			if k < len(rs) && (rs[k] == ':' || (quote == 0 && rs[k] == '=')) {
				span(&sb, "attr", string(rs[i:j]))
			} else {
				span(&sb, "string", string(rs[i:j]))
			}
			i = j
		case quote == 0 && lineStart && (isIdentStart(c) || c == '['):
			// bare key: up to ':' or '=' on this line
			j := i
			for j < len(rs) && rs[j] != '\n' && rs[j] != ':' && rs[j] != '=' {
				j++
			}
			key := strings.TrimRight(string(rs[i:j]), " \t")
			if j < len(rs) && rs[j] != '\n' && key != "" && !strings.ContainsAny(key, " \t") {
				span(&sb, "attr", key)
				i += len([]rune(key))
			} else {
				sb.WriteString(html.EscapeString(string(c)))
				i++
			}
		case unicode.IsDigit(c) || (c == '-' && i+1 < len(rs) && unicode.IsDigit(rs[i+1])):
			j := i + 1
			for j < len(rs) && (unicode.IsDigit(rs[j]) || strings.ContainsRune(".eE+-", rs[j])) {
				j++
			}
			span(&sb, "number", string(rs[i:j]))
			i = j
		case isIdentStart(c):
			j := i + 1
			for j < len(rs) && isIdent(rs[j]) {
				j++
			}
			if w := string(rs[i:j]); L.lit[w] {
				span(&sb, "literal", w)
			} else {
				sb.WriteString(html.EscapeString(w))
			}
			i = j
		default:
			sb.WriteString(html.EscapeString(string(c)))
			i++
		}
		if c != ' ' && c != '\t' && !(c == '-' && quote == 0) {
			lineStart = false
		}
	}
	return sb.String()
}

// highlightMarkup colours HTML/XML tags, attribute names, attribute values and comments.
func highlightMarkup(code string) string {
	rs := []rune(code)
	var sb strings.Builder
	for i := 0; i < len(rs); {
		if hasPrefixAt(rs, i, "<!--") {
			j := i + 4
			for j < len(rs) && !hasPrefixAt(rs, j, "-->") {
				j++
			}
			j = min(len(rs), j+3)
			span(&sb, "comment", string(rs[i:j]))
			i = j
			continue
		}
		if rs[i] == '<' && i+1 < len(rs) && (isIdentStart(rs[i+1]) || rs[i+1] == '/' || rs[i+1] == '!' || rs[i+1] == '?') {
			j := i + 1
			sb.WriteString("&lt;")
			if rs[j] == '/' || rs[j] == '!' || rs[j] == '?' {
				sb.WriteString(html.EscapeString(string(rs[j])))
				j++
			}
			k := j
			for k < len(rs) && (isIdent(rs[k]) || rs[k] == '-' || rs[k] == ':' || rs[k] == '.') {
				k++
			}
			span(&sb, "name", string(rs[j:k]))
			j = k
			for j < len(rs) && rs[j] != '>' {
				switch {
				case rs[j] == '"' || rs[j] == '\'':
					e := scanString(rs, j, false)
					span(&sb, "string", string(rs[j:e]))
					j = e
				case isIdentStart(rs[j]):
					e := j
					for e < len(rs) && (isIdent(rs[e]) || rs[e] == '-' || rs[e] == ':') {
						e++
					}
					span(&sb, "attr", string(rs[j:e]))
					j = e
				default:
					sb.WriteString(html.EscapeString(string(rs[j])))
					j++
				}
			}
			if j < len(rs) {
				sb.WriteString("&gt;")
				j++
			}
			i = j
			continue
		}
		sb.WriteString(html.EscapeString(string(rs[i])))
		i++
	}
	return sb.String()
}
