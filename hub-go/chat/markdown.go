package chat

import (
	"bytes"
	"html"
	"net/url"
	"strconv"
	"strings"

	"github.com/yuin/goldmark"
	"github.com/yuin/goldmark/ast"
	"github.com/yuin/goldmark/extension"
	extast "github.com/yuin/goldmark/extension/ast"
	"github.com/yuin/goldmark/parser"
	"github.com/yuin/goldmark/renderer"
	renderer_html "github.com/yuin/goldmark/renderer/html"
	"github.com/yuin/goldmark/text"
	"github.com/yuin/goldmark/util"
)

// Segment is a rendered piece of a message: "html", a "code" block (lang + code, drawn with a label and a copy
// button) or "ansi" command output (html with colour spans, plus its line count).
type Segment struct {
	Type  string `json:"type"`
	HTML  string `json:"html,omitempty"`
	Lang  string `json:"lang,omitempty"`
	Code  string `json:"code,omitempty"`
	Lines int    `json:"lines,omitempty"`
}

func newMD(hard bool) goldmark.Markdown {
	ropts := []renderer.Option{}
	if hard {
		ropts = append(ropts, renderer_html.WithHardWraps())
	}
	return goldmark.New(
		goldmark.WithExtensions(extension.Table, extension.Strikethrough, extension.TaskList, extension.Linkify),
		goldmark.WithParserOptions(parser.WithAutoHeadingID()),
		goldmark.WithRendererOptions(ropts...), // raw HTML is off by default (no html.WithUnsafe)
	)
}

var (
	mdChat   = newMD(false)
	mdScreen = newMD(true) // text from a screen keeps its line breaks
)

// SafeURL allows only http, https and mailto.
func SafeURL(u string) bool {
	u = strings.TrimSpace(u)
	if u == "" {
		return false
	}
	p, err := url.Parse(u)
	if err != nil {
		return false
	}
	switch strings.ToLower(p.Scheme) {
	case "http", "https", "mailto":
		return true
	}
	return false
}

var (
	lineFrag = rx(`^L(\d{1,6})\b`)
	winDrive = rx(`^/[A-Za-z]:/`)
)

// fileTarget is the path and line (0 when none) of a local file:///abs#L12 destination.
func fileTarget(dest []byte) (path string, line int, ok bool) {
	dest = util.UnescapePunctuations(util.ResolveNumericReferences(util.ResolveEntityNames(dest)))
	u, err := url.Parse(strings.TrimSpace(string(dest)))
	if err != nil || u.Scheme != "file" || u.Opaque != "" || (u.Host != "" && u.Host != "localhost") ||
		!strings.HasPrefix(u.Path, "/") || u.Path == "/" || strings.ContainsRune(u.Path, 0) {
		return "", 0, false
	}
	path = u.Path
	if winDrive.MatchString(path) {
		path = path[1:]
	}
	if m := lineFrag.FindStringSubmatch(u.Fragment); m != nil {
		line, _ = strconv.Atoi(m[1])
	}
	return path, line, true
}

// fileRef replaces a file link with an inert span that Linkify turns into a viewer link. The label stays as
// parsed nodes, so goldmark renders and escapes it.
func fileRef(n ast.Node, path string, line int, label []ast.Node) {
	parent := n.Parent()
	if parent == nil {
		return
	}
	code := func(s string) ast.Node {
		v := ast.NewString([]byte(s))
		v.SetCode(true) // written verbatim
		return v
	}
	parent.InsertBefore(parent, n, code(`<span class="fref" data-path="`+html.EscapeString(path)+`" data-line="`+strconv.Itoa(line)+`">`))
	for _, c := range label {
		parent.InsertBefore(parent, n, c)
	}
	parent.InsertBefore(parent, n, code("</span>"))
	parent.RemoveChild(parent, n)
}

// RenderMarkdown renders chat markdown: raw HTML is not emitted, links keep only http/https/mailto, images are
// never loaded (they become their alt text), file:// links become inert spans (see Linkify), so a transcript cannot make a viewer's browser fetch anything.
// Code blocks come back as their own segments.
func RenderMarkdown(src string, fromScreen bool) []Segment {
	md := mdChat
	if fromScreen {
		md = mdScreen
	}
	source := []byte(src)
	doc := md.Parser().Parse(text.NewReader(source))

	// Unsafe links and images lose their target but keep what they said.
	var bad []ast.Node
	_ = ast.Walk(doc, func(n ast.Node, entering bool) (ast.WalkStatus, error) {
		if !entering {
			return ast.WalkContinue, nil
		}
		switch v := n.(type) {
		case *ast.Image:
			bad = append(bad, n)
		case *ast.Link:
			if !SafeURL(string(v.Destination)) {
				bad = append(bad, n)
			}
		case *ast.AutoLink:
			u := string(v.URL(source))
			if v.AutoLinkType == ast.AutoLinkEmail {
				u = "mailto:" + u
			}
			if !SafeURL(u) {
				bad = append(bad, n)
			}
		}
		return ast.WalkContinue, nil
	})
	for _, n := range bad {
		switch v := n.(type) {
		case *ast.Link:
			if path, line, ok := fileTarget(v.Destination); ok {
				var kids []ast.Node
				for c := v.FirstChild(); c != nil; c = c.NextSibling() {
					kids = append(kids, c)
				}
				if len(kids) == 0 {
					kids = []ast.Node{ast.NewString([]byte(path[strings.LastIndex(path, "/")+1:]))}
				}
				fileRef(n, path, line, kids)
				continue
			}
		case *ast.AutoLink:
			if path, line, ok := fileTarget(v.URL(source)); ok {
				fileRef(n, path, line, []ast.Node{ast.NewString([]byte(path))})
				continue
			}
		}
		var label string
		switch v := n.(type) {
		case *ast.AutoLink:
			label = string(v.URL(source))
		default:
			label = string(n.Text(source))
		}
		if label == "" {
			if l, ok := n.(*ast.Link); ok {
				label = string(l.Destination)
			}
		}
		parent := n.Parent()
		if parent == nil {
			continue
		}
		parent.ReplaceChild(parent, n, ast.NewString([]byte(label)))
	}
	_ = extast.TaskCheckBox{} // keep the extension import honest

	var segs []Segment
	var pending bytes.Buffer
	flush := func() {
		if pending.Len() > 0 {
			segs = append(segs, Segment{Type: "html", HTML: ExternalLinks(pending.String())})
			pending.Reset()
		}
	}
	for n := doc.FirstChild(); n != nil; n = n.NextSibling() {
		switch b := n.(type) {
		case *ast.FencedCodeBlock:
			flush()
			var code strings.Builder
			for i := 0; i < b.Lines().Len(); i++ {
				l := b.Lines().At(i)
				code.Write(l.Value(source))
			}
			lang := ""
			if b.Info != nil {
				lang = strings.TrimSpace(string(b.Info.Segment.Value(source)))
			}
			segs = append(segs, Segment{Type: "code", Lang: lang, Code: strings.TrimSuffix(code.String(), "\n")})
		case *ast.CodeBlock:
			flush()
			var code strings.Builder
			for i := 0; i < b.Lines().Len(); i++ {
				l := b.Lines().At(i)
				code.Write(l.Value(source))
			}
			segs = append(segs, Segment{Type: "code", Code: strings.TrimSuffix(code.String(), "\n")})
		default:
			_ = md.Renderer().Render(&pending, source, n)
		}
	}
	flush()
	return segs
}

// SegmentsHTML flattens segments into one HTML string (code blocks as <pre><code>), for a client that does not
// draw segments itself.
func SegmentsHTML(segs []Segment) string {
	var sb strings.Builder
	for _, s := range segs {
		switch s.Type {
		case "code":
			sb.WriteString(CodeBlockHTML(s.Code, s.Lang))
		case "ansi":
			sb.WriteString("<pre class=\"ansi\">" + s.HTML + "</pre>\n")
		default:
			sb.WriteString(s.HTML)
		}
	}
	return sb.String()
}
