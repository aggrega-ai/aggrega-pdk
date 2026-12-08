// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

/**
 * Holds each example's JSON Pointer token escape to the shared vector that the
 * aggrega-abi repository publishes (pointer_escape.json), read from the
 * aggrega-abi checkout beside this repository. Each example carries its own copy
 * of the escape, so each is asserted here.
 */

import { test } from "node:test";
import { strict as assert } from "node:assert";

import { escapePointerToken as governanceEscape } from "../examples/governance-adapter-skeleton/src/pointer.ts";
import { escapePointerToken as labelTransformEscape } from "../examples/label-transform/src/pointer.ts";
import { readVector, vectorFileSkip } from "./abi_vectors.ts";

const VECTOR = "pointer_escape.json";
const vectorSkip = vectorFileSkip(VECTOR);

interface Case {
  name: string;
  token: string;
  escaped: string;
}

function cases(): Case[] {
  const doc = JSON.parse(readVector(VECTOR)) as { cases: Case[] };
  assert.ok(doc.cases.length > 0, "the pointer escape vector holds no case");
  return doc.cases;
}

const escapes: Array<[string, (token: string) => string]> = [
  ["governance-adapter-skeleton", governanceEscape],
  ["label-transform", labelTransformEscape],
];

for (const [example, escape] of escapes) {
  test(`the ${example} example escapes every vector token`, { skip: vectorSkip }, () => {
    for (const c of cases()) {
      assert.equal(escape(c.token), c.escaped, `case ${c.name}`);
    }
  });
}
