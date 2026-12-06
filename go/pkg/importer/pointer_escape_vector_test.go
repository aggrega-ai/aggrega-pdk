// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

package importer

import (
	"testing"

	"github.com/aggrega-ai/aggrega-pdk/go/internal/pointerescapevector"
)

// TestPointerMatchesTheVector holds the pointer writer to the shared vector
// aggrega-abi publishes: one token yields a slash and its escaped form.
func TestPointerMatchesTheVector(t *testing.T) {
	pointerescapevector.CheckEscape(t, func(token string) string {
		return Pointer(token)[1:]
	})
}

// TestPointerTokensMatchesTheVector holds the pointer reader to the same vector.
func TestPointerTokensMatchesTheVector(t *testing.T) {
	pointerescapevector.CheckUnescape(t, func(escaped string) string {
		tokens, err := pointerTokens("/" + escaped)
		if err != nil || len(tokens) != 1 {
			t.Fatalf("pointerTokens(%q) = %q, %v; want one token", "/"+escaped, tokens, err)
		}
		return tokens[0]
	})
}
