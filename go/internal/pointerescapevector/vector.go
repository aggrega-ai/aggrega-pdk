// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

// Package pointerescapevector reads the shared JSON Pointer token escape vector
// that aggrega-abi publishes, for the tests that hold each escape and unescape in
// this repository to it. It is imported by tests only.
//
// The vector is read from the aggrega-abi checkout beside this repository
// (aggrega-pdk/ and aggrega-abi/ as siblings), the way the wire tests read the
// shared payload vectors. A test skips when the aggrega-abi checkout is absent, or
// when it is present without the vector file (the file ships from the next
// aggrega-abi release); the skip message names the path. Any other failure to read
// or parse the file fails the test.
package pointerescapevector

import (
	"encoding/json"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"runtime"
	"testing"
)

// Case is one vector entry: a reference token and its RFC 6901 escaped form. Each
// case holds in both directions.
type Case struct {
	Name    string `json:"name"`
	Token   string `json:"token"`
	Escaped string `json:"escaped"`
}

// canonicalPath is where the vector lives in the aggrega-abi checkout beside this
// repository.
func canonicalPath() string {
	_, file, _, _ := runtime.Caller(0)
	// file is aggrega-pdk/go/internal/pointerescapevector/vector.go.
	return filepath.Join(filepath.Dir(file), "..", "..", "..", "..", "aggrega-abi", "testdata", "pointer_escape.json")
}

// Cases returns the vector's cases, skipping the calling test when aggrega-abi is
// not checked out beside this repository.
func Cases(t testing.TB) []Case {
	t.Helper()
	path := canonicalPath()
	raw, err := os.ReadFile(path)
	if errors.Is(err, fs.ErrNotExist) {
		checkout := filepath.Dir(filepath.Dir(path))
		if _, statErr := os.Stat(checkout); errors.Is(statErr, fs.ErrNotExist) {
			t.Skipf("skipped: aggrega-abi is not checked out beside aggrega-pdk (looked for %s)", checkout)
		}
		t.Skipf("skipped: pointer_escape.json is absent from the aggrega-abi checkout (looked for %s); it ships from the next aggrega-abi release", path)
	}
	if err != nil {
		t.Fatalf("aggrega-abi is checked out but its pointer escape vector cannot be read: %v", err)
	}
	var doc struct {
		Cases []Case `json:"cases"`
	}
	if err := json.Unmarshal(raw, &doc); err != nil {
		t.Fatalf("pointer escape vector %s does not parse: %v", path, err)
	}
	if len(doc.Cases) == 0 {
		t.Fatalf("pointer escape vector %s holds no case", path)
	}
	return doc.Cases
}

// CheckEscape asserts that escape maps every case's token to its escaped form.
func CheckEscape(t *testing.T, escape func(token string) string) {
	t.Helper()
	for _, c := range Cases(t) {
		if got := escape(c.Token); got != c.Escaped {
			t.Errorf("case %q: escape(%q) = %q, want %q", c.Name, c.Token, got, c.Escaped)
		}
	}
}

// CheckUnescape asserts that unescape maps every case's escaped form to its token.
func CheckUnescape(t *testing.T, unescape func(escaped string) string) {
	t.Helper()
	for _, c := range Cases(t) {
		if got := unescape(c.Escaped); got != c.Token {
			t.Errorf("case %q: unescape(%q) = %q, want %q", c.Name, c.Escaped, got, c.Token)
		}
	}
}
