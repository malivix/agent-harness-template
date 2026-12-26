package main

import (
	"go/ast"
	"go/token"
)

type function struct {
	Kind        string `json:"kind"`
	Path        string `json:"path"`
	First       int    `json:"first"`
	Last        int    `json:"last"`
	Role        string `json:"role"`
	Name        string `json:"name"`
	Owner       string `json:"owner"`
	Decisions   int    `json:"decisions"`
	Depth       int    `json:"depth"`
	Ifs         int    `json:"ifs"`
	Loops       int    `json:"loops"`
	Endless     int    `json:"endless"`
	Switches    int    `json:"switches"`
	Arms        int    `json:"arms"`
	Defaults    int    `json:"defaults"`
	Ternaries   int    `json:"ternaries"`
	Handlers    int    `json:"handlers"`
	ListLoops   int    `json:"list_loops"`
	ListFilters int    `json:"list_filters"`
	Ands        int    `json:"ands"`
	Ors         int    `json:"ors"`
	Coalesces   int    `json:"coalesces"`
}

// walker visits one node with the function around it. Outside every function it counts into a
// record that nobody prints.
type walker struct {
	source *source
	found  *[]any
	inside *function
	owner  string
	depth  int
}

func shape(parsed *source) []any {
	var found []any
	ast.Walk(walker{source: parsed, found: &found, inside: &function{}}, parsed.tree)
	return found
}

// open enters one more control block.
func (w walker) open() walker {
	w.depth++
	w.inside.Depth = max(w.inside.Depth, w.depth)
	return w
}

func (w walker) Visit(node ast.Node) ast.Visitor {
	switch n := node.(type) {
	case *ast.FuncDecl:
		if n.Body != nil {
			w.function(n, n.Type.Func, n.Body.Rbrace, "function", n.Name.Name, receiver(n))
		}
		return nil
	case *ast.FuncLit:
		w.function(n, n.Type.Func, n.Body.Rbrace, "closure", "", w.owner)
		return nil
	case *ast.IfStmt:
		w.open().chain(n)
		return nil
	case *ast.ForStmt:
		if n.Cond == nil {
			w.inside.Endless++
		} else {
			w.inside.Loops++
			w.inside.Decisions++
		}
		return w.open()
	case *ast.RangeStmt:
		w.inside.Loops++
		w.inside.Decisions++
		return w.open()
	case *ast.SwitchStmt:
		w.choice(n.Body, true)
		return w.open()
	case *ast.TypeSwitchStmt:
		w.choice(n.Body, true)
		return w.open()
	case *ast.SelectStmt:
		w.choice(n.Body, false)
		return w.open()
	case *ast.BinaryExpr:
		switch n.Op {
		case token.LAND:
			w.inside.Ands++
		case token.LOR:
			w.inside.Ors++
		}
	}
	return w
}

func (w walker) function(node ast.Node, first, last token.Pos, role, name, owner string) {
	record := &function{Kind: "function", Path: w.source.path, First: w.source.line(first),
		Last: w.source.line(last), Role: role, Name: name, Owner: owner}
	*w.found = append(*w.found, record)
	inner := walker{source: w.source, found: w.found, inside: record, owner: w.owner}
	if name != "" {
		inner.owner = name
	}
	switch n := node.(type) {
	case *ast.FuncDecl:
		// The receiver stands after `func`, so it belongs to the function too.
		if n.Recv != nil {
			ast.Walk(inner, n.Recv)
		}
		ast.Walk(inner, n.Type)
		ast.Walk(inner, n.Body)
	case *ast.FuncLit:
		ast.Walk(inner, n.Type)
		ast.Walk(inner, n.Body)
	}
}

// chain walks `if` and its `else if`s as one block.
func (w walker) chain(n *ast.IfStmt) {
	for {
		w.inside.Ifs++
		w.inside.Decisions++
		if n.Init != nil {
			ast.Walk(w, n.Init)
		}
		ast.Walk(w, n.Cond)
		ast.Walk(w, n.Body)
		next, chained := n.Else.(*ast.IfStmt)
		if !chained {
			break
		}
		n = next
	}
	if n.Else != nil {
		ast.Walk(w, n.Else)
	}
}

// choice counts the arms of a switch. A value that fits no arm goes past a `switch`, but `select` waits.
func (w walker) choice(body *ast.BlockStmt, passes bool) {
	defaults := 0
	for _, arm := range body.List {
		switch a := arm.(type) {
		case *ast.CaseClause:
			if a.List == nil {
				defaults++
			}
		case *ast.CommClause:
			if a.Comm == nil {
				defaults++
			}
		}
	}
	ways := len(body.List)
	if passes && defaults == 0 {
		ways++
	}
	w.inside.Switches++
	w.inside.Arms += len(body.List)
	w.inside.Defaults += defaults
	w.inside.Decisions += max(ways-1, 0)
}

// receiver is the name of the type that a method belongs to.
func receiver(n *ast.FuncDecl) string {
	if n.Recv == nil || len(n.Recv.List) == 0 {
		return ""
	}
	kind := n.Recv.List[0].Type
	for {
		switch t := kind.(type) {
		case *ast.StarExpr:
			kind = t.X
		case *ast.ParenExpr:
			kind = t.X
		case *ast.IndexExpr:
			kind = t.X
		case *ast.IndexListExpr:
			kind = t.X
		case *ast.Ident:
			return t.Name
		default:
			return ""
		}
	}
}
