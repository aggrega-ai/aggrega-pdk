// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

//! A guest names every socket payload type through the kit's crate root, with no
//! direct dependency on the codec crate.

#![allow(unused_imports)]

use aggrega_pdk_rust::{
    AnnotationInjection, AnnotationSource, AnnotationTarget, AnnotationTransformInput,
    AnnotationTransformOutput, ArtifactProjectionEntry, ArtifactsProjection, CarveInput,
    CarveOutput, DocumentSet, FRPStepInput, FRPStepOutput, JSONPatchOp, MutatorSource,
    PolicySource, PrecedingStep, ReassembleInput, ReassembleOutput, RenderPolicyInput,
    RenderedArtifact, RenderedNameInput, RenderedNameOutput, SideEffect, SideEffectFile, Unit,
    ValidateNodeOutput,
};

#[test]
fn reexports_every_payload_type() {
    // The imports above are the assertion: an unresolved one fails to compile.
    let _ = std::any::type_name::<RenderPolicyInput>();
}
