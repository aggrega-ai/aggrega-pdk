// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

/**
 * Escapes one JSON Pointer reference token per RFC 6901: "~" becomes "~0" and
 * "/" becomes "~1". The order matters: "~" is escaped first so a "/" rewritten
 * to "~1" is not re-escaped. A label key or node name carrying a "/" would
 * otherwise address a nested location rather than one entry.
 *
 * The shared pointer escape vector that aggrega-abi publishes holds this
 * function to the same result as every other implementation; the test reads it
 * from the aggrega-abi checkout beside this repository.
 */
export function escapePointerToken(token: string): string {
  return token.replace(/~/g, "~0").replace(/\//g, "~1");
}
