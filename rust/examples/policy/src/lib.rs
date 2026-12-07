// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

//! Fixture governance plugin for the `ir-verdict` role, for the Aggrega Wasm runtime.
//!
//! Emits a deterministic two-verdict [`PolicyOutput`]: one
//! halt verdict and one info verdict. The fixture does not inspect the
//! input graph; the outputs are constants so end-to-end tests can
//! assert exact equality of the emitted shape.
//!
//! The `report_incomplete` export emits the shape a verdict-role plugin returns when the
//! evaluation itself did not complete: no verdicts and a non-empty `error`.
//!
//! The role's payload and result travel as canonical CBOR, so the export takes
//! and returns bytes and writes its result with `PolicyOutput::encode_cbor`.

use aggrega_pdk_rust::{
    encode_descriptor, Diagnostic, PluginDescriptor, PluginDescriptorMeta, PluginExport,
    PolicyOutput, API_VERSION,
};
use extism_pdk::{plugin_fn, FnResult};

/// The static `describe()` self-report: a `governance`
/// plugin for the `ir-verdict` role, whose `verdict_ir` export the host
/// validates before dispatch.
fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        abi_version: API_VERSION.to_string(),
        plugin_type: "governance".to_string(),
        // This sentence is the same in the Go, Rust and TypeScript reference policy examples on purpose, so the
        // three examples describe one contract. An edit here is made in the other two as well:
        // go/examples/policy/main.go and typescript/examples/policy/src/index.ts.
        description: "Report deterministic halt and info policy verdicts over the build graph."
            .to_string(),
        exports: vec![
            PluginExport {
                name: "verdict_ir".to_string(),
                ..Default::default()
            },
            PluginExport {
                name: "report_incomplete".to_string(),
                ..Default::default()
            },
        ],
        metadata: Some(Box::new(PluginDescriptorMeta {
            author: "aggrega".to_string(),
            license: "Apache-2.0".to_string(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// The host calls `describe()` once at load to read the plugin's static
/// self-report before dispatching `verdict_ir`.
#[plugin_fn]
pub fn describe() -> FnResult<String> {
    Ok(encode_descriptor(&descriptor()))
}

#[plugin_fn]
pub fn verdict_ir(_input: Vec<u8>) -> FnResult<Vec<u8>> {
    let out = PolicyOutput {
        results: vec![
            Diagnostic {
                severity: "halt".to_string(),
                message: "fixture rule B: deliberate fail for end-to-end coverage".to_string(),
                ..Default::default()
            },
            Diagnostic {
                severity: "info".to_string(),
                message: "fixture rule A: advisory note".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    Ok(out.encode_cbor()?)
}

/// The host dispatches `report_incomplete` when an attachment names it as its
/// entry function. The output carries an error and no verdicts: the shape a
/// verdict-role plugin returns when the evaluation did not complete, as opposed
/// to a halt verdict reporting a rule that fired on a run that did.
#[plugin_fn]
pub fn report_incomplete(_input: Vec<u8>) -> FnResult<Vec<u8>> {
    let out = PolicyOutput {
        results: vec![],
        error: "fixture rule set could not be evaluated: no rule source was supplied".to_string(),
    };
    Ok(out.encode_cbor()?)
}
