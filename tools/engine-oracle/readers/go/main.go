// The common form for Go files, from go/parser. See ../../README.md.
package main

import (
	"bufio"
	"encoding/json"
	"errors"
	"fmt"
	"go/ast"
	"go/parser"
	"go/scanner"
	"go/token"
	"io"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"unicode/utf8"
)

type fileLine struct {
	Kind   string `json:"kind"`
	Path   string `json:"path"`
	Status string `json:"status"`
	Line   int    `json:"line"`
	Reason string `json:"reason"`
	UTF8   bool   `json:"utf8"`
}

// source is a parsed file with what turns a position into a line or a text.
type source struct {
	path string
	text []byte
	set  *token.FileSet
	tree *ast.File
}

// line ignores `//line` comments, which would name lines of another file.
func (s *source) line(pos token.Pos) int { return s.set.PositionFor(pos, false).Line }

func (s *source) written(from, to token.Pos) string {
	start, end := s.set.PositionFor(from, false).Offset, s.set.PositionFor(to, false).Offset
	return string(s.text[start:end])
}

func parse(root, path string) (*source, fileLine) {
	file := fileLine{Kind: "file", Path: path, Status: "refused", UTF8: true}
	text, err := os.ReadFile(filepath.Join(root, path))
	if err != nil {
		file.Reason = err.Error()
		return nil, file
	}
	file.UTF8 = utf8.Valid(text)
	set := token.NewFileSet()
	tree, err := parser.ParseFile(set, "", text, parser.SkipObjectResolution|parser.ParseComments)
	if err != nil {
		var list scanner.ErrorList
		file.Reason = err.Error()
		if errors.As(err, &list) && len(list) > 0 {
			file.Line, file.Reason = lineOf(text, list[0].Pos.Offset), list[0].Msg
		}
		return nil, file
	}
	file.Status = "read"
	return &source{path: path, text: text, set: set, tree: tree}, file
}

func lineOf(text []byte, offset int) int {
	return 1 + strings.Count(string(text[:min(offset, len(text))]), "\n")
}

func run(mode, root string, paths []string, out io.Writer) error {
	encoder := json.NewEncoder(out)
	encoder.SetEscapeHTML(false)
	for _, path := range paths {
		if path == "" {
			continue
		}
		parsed, file := parse(root, path)
		if err := encoder.Encode(file); err != nil {
			return err
		}
		if parsed == nil {
			continue
		}
		var found []any
		if mode == "facts" {
			found = facts(parsed)
		} else {
			found = shape(parsed)
		}
		for _, record := range found {
			if err := encoder.Encode(record); err != nil {
				return err
			}
		}
	}
	return nil
}

func main() {
	if len(os.Args) == 2 && os.Args[1] == "--version" {
		fmt.Println("go/parser of", runtime.Version())
		return
	}
	if len(os.Args) != 3 {
		fmt.Fprintln(os.Stderr, "use: reader functions|facts <root>")
		os.Exit(2)
	}
	list, err := io.ReadAll(os.Stdin)
	if err == nil {
		out := bufio.NewWriter(os.Stdout)
		err = errors.Join(run(os.Args[1], os.Args[2], strings.Split(string(list), "\x00"), out), out.Flush())
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
