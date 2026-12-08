// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

package aggrega_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// exampleRoots are the per-language example trees of this repository, relative
// to this package directory.
var exampleRoots = []string{"../../examples", "../../../rust/examples", "../../../typescript/examples"}

// TestEveryPdkExampleDirectoryNamesALiveRole pins that no example directory is
// named for the retired mutator socket: the example that rewrites node labels
// is named for the label-transform role it implements.
func TestEveryPdkExampleDirectoryNamesALiveRole(t *testing.T) {
	t.Parallel()
	for _, root := range exampleRoots {
		entries, err := os.ReadDir(root)
		if err != nil {
			t.Fatalf("read %s: %v", root, err)
		}
		for _, e := range entries {
			if e.IsDir() && strings.HasPrefix(e.Name(), "mutator") {
				t.Errorf("%s holds example directory %q: name it for the label-transform role", filepath.ToSlash(root), e.Name())
			}
		}
	}
}

// TestNoPdkExampleOrCrateIsNamedFrp pins that the pipeline-step examples carry
// the wire's own name for the socket: no example directory and no Rust crate
// name starts with the retired abbreviation.
func TestNoPdkExampleOrCrateIsNamedFrp(t *testing.T) {
	t.Parallel()
	for _, root := range exampleRoots {
		entries, err := os.ReadDir(root)
		if err != nil {
			t.Fatalf("read %s: %v", root, err)
		}
		for _, e := range entries {
			if !e.IsDir() {
				continue
			}
			if strings.HasPrefix(e.Name(), "frp") {
				t.Errorf("%s holds example directory %q: name it for the pipeline-step socket", filepath.ToSlash(root), e.Name())
			}
			manifest, err := os.ReadFile(filepath.Join(root, e.Name(), "Cargo.toml"))
			if err != nil {
				continue
			}
			for _, line := range strings.Split(string(manifest), "\n") {
				if v, ok := strings.CutPrefix(strings.TrimSpace(line), "name = \""); ok && strings.HasPrefix(v, "frp") {
					t.Errorf("%s/%s/Cargo.toml names crate %q: name it for the pipeline-step socket", filepath.ToSlash(root), e.Name(), strings.TrimSuffix(v, "\""))
				}
			}
		}
	}
}
