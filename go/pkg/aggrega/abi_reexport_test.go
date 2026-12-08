// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

package aggrega

import (
	"go/ast"
	"go/parser"
	"go/token"
	"os/exec"
	"path/filepath"
	"sort"
	"strings"
	"testing"
)

// notReexported names the generated struct types the kit deliberately leaves
// out, each with its reason. A type absent from this list and from the kit's
// aliases fails TestKitReexportsEverySocketPayloadType.
var notReexported = map[string]string{}

// abiPackageDir returns the directory of the abi package the kit aliases.
func abiPackageDir(t *testing.T) string {
	t.Helper()
	out, err := exec.Command("go", "list", "-f", "{{.Dir}}", "github.com/aggrega-ai/aggrega-abi/go/pkg/abi").Output()
	if err != nil {
		t.Fatalf("locating the abi package: %v", err)
	}
	return strings.TrimSpace(string(out))
}

// generatedStructs returns the exported struct type names declared in the
// generated files of dir.
func generatedStructs(t *testing.T, dir string) []string {
	t.Helper()
	files, err := filepath.Glob(filepath.Join(dir, "*_gen.go"))
	if err != nil || len(files) == 0 {
		t.Fatalf("no generated files under %s (err %v)", dir, err)
	}
	var names []string
	fset := token.NewFileSet()
	for _, f := range files {
		parsed, err := parser.ParseFile(fset, f, nil, 0)
		if err != nil {
			t.Fatalf("parsing %s: %v", f, err)
		}
		for _, d := range parsed.Decls {
			gd, ok := d.(*ast.GenDecl)
			if !ok || gd.Tok != token.TYPE {
				continue
			}
			for _, s := range gd.Specs {
				ts := s.(*ast.TypeSpec)
				if _, isStruct := ts.Type.(*ast.StructType); isStruct && ts.Name.IsExported() {
					names = append(names, ts.Name.Name)
				}
			}
		}
	}
	sort.Strings(names)
	return names
}

// aliasedNames returns the abi types abi_reexport.go aliases.
func aliasedNames(t *testing.T) map[string]bool {
	t.Helper()
	parsed, err := parser.ParseFile(token.NewFileSet(), "abi_reexport.go", nil, 0)
	if err != nil {
		t.Fatalf("parsing abi_reexport.go: %v", err)
	}
	aliased := map[string]bool{}
	ast.Inspect(parsed, func(n ast.Node) bool {
		ts, ok := n.(*ast.TypeSpec)
		if !ok || !ts.Assign.IsValid() {
			return true
		}
		// The aliased type is the first selector in the right-hand side; a
		// generic alias (OrderedMap[V]) wraps it in an index expression.
		ast.Inspect(ts.Type, func(m ast.Node) bool {
			if sel, ok := m.(*ast.SelectorExpr); ok {
				aliased[sel.Sel.Name] = true
				return false
			}
			return true
		})
		return true
	})
	return aliased
}

// TestKitReexportsEverySocketPayloadType holds that every struct the generated
// codecs carry is aliased by the kit, except the ones notReexported names.
func TestKitReexportsEverySocketPayloadType(t *testing.T) {
	structs := generatedStructs(t, abiPackageDir(t))
	aliased := aliasedNames(t)
	if !aliased["RenderNodeInput"] {
		t.Fatalf("the alias scan did not find RenderNodeInput; the scan is broken")
	}
	found := false
	for _, n := range structs {
		if n == "RenderNodeInput" {
			found = true
		}
	}
	if !found {
		t.Fatalf("the struct scan did not find RenderNodeInput; the scan is broken")
	}
	var missing []string
	for _, n := range structs {
		if aliased[n] {
			continue
		}
		if _, exempt := notReexported[n]; exempt {
			continue
		}
		missing = append(missing, n)
	}
	if len(missing) > 0 {
		t.Errorf("the kit does not re-export %d socket payload types: %s", len(missing), strings.Join(missing, ", "))
	}
}
