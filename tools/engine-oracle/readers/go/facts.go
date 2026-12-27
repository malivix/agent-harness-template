package main

import (
	"go/ast"
	"go/token"
	"slices"
	"strconv"
	"strings"
)

type importLine struct {
	Kind     string `json:"kind"`
	Path     string `json:"path"`
	Line     int    `json:"line"`
	Form     string `json:"form"`
	Module   string `json:"module"`
	Name     string `json:"name"`
	Alias    string `json:"alias"`
	Level    int    `json:"level"`
	TypeOnly bool   `json:"type_only"`
}

type callLine struct {
	Kind   string `json:"kind"`
	Path   string `json:"path"`
	Line   int    `json:"line"`
	Form   string `json:"form"`
	Callee string `json:"callee"`
	Args   int    `json:"args"`
}

type literalLine struct {
	Kind string `json:"kind"`
	Path string `json:"path"`
	Line int    `json:"line"`
	Form string `json:"form"`
	Text string `json:"text"`
}

type typeLine struct {
	Kind string `json:"kind"`
	Path string `json:"path"`
	Line int    `json:"line"`
	Form string `json:"form"`
	Name string `json:"name"`
}

func facts(s *source) []any {
	var found []any
	ast.Inspect(s.tree, func(node ast.Node) bool {
		switch n := node.(type) {
		case *ast.ImportSpec:
			found = append(found, imported(s, n))
			return false
		case *ast.CallExpr:
			callee, end := chain(n.Fun)
			found = append(found, callLine{"call", s.path, s.line(end), "call", callee, len(n.Args)})
		case *ast.BasicLit:
			// Value has lost each carriage return of a raw text, so the source itself is read.
			text := s.written(n.Pos(), n.End())
			found = append(found, literalLine{"literal", s.path, s.line(n.Pos()), literalForm(n.Kind), text})
		case *ast.TypeSpec:
			found = append(found, typeLine{"type", s.path, s.line(n.Name.Pos()), typeForm(n), n.Name.Name})
		}
		return true
	})
	return found
}

func imported(s *source, n *ast.ImportSpec) importLine {
	alias := ""
	if n.Name != nil {
		alias = n.Name.Name
	}
	module, err := strconv.Unquote(n.Path.Value)
	if err != nil {
		module = n.Path.Value
	}
	return importLine{Kind: "import", Path: s.path, Line: s.line(n.Pos()), Form: "import", Module: module, Alias: alias}
}

// chain gives the names of a callee and a place on the line of the last one.
func chain(callee ast.Expr) (string, token.Pos) {
	var names []string
	place := token.NoPos
	for {
		switch n := callee.(type) {
		case *ast.ParenExpr:
			callee = n.X
			continue
		case *ast.IndexListExpr:
			// Two or more are always types. One alone looks like the index of a list and stays "?".
			callee = n.X
			continue
		case *ast.SelectorExpr:
			names = append(names, n.Sel.Name)
			if !place.IsValid() {
				place = n.Sel.Pos()
			}
			callee = n.X
			continue
		case *ast.Ident:
			names = append(names, n.Name)
		default:
			names = append(names, "?")
		}
		if !place.IsValid() {
			// The last byte, because End is one behind and could stand on the next line.
			place = callee.End() - 1
		}
		slices.Reverse(names)
		return strings.Join(names, "."), place
	}
}

func literalForm(kind token.Token) string {
	switch kind {
	case token.STRING:
		return "text"
	case token.CHAR:
		return "char"
	default:
		return "number"
	}
}

func typeForm(n *ast.TypeSpec) string {
	if n.Assign.IsValid() {
		return "alias"
	}
	switch n.Type.(type) {
	case *ast.StructType:
		return "struct"
	case *ast.InterfaceType:
		return "interface"
	default:
		return "defined"
	}
}
