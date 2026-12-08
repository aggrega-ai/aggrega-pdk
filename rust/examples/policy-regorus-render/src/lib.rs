// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Cognitio s.r.l.

//! Reference governance plugin for the `render-verdict` role, backed by an
//! embedded Rego evaluator.
//!
//! This is the `render-verdict` sibling of the `ir-verdict` embedded-Rego
//! governance plugin. Where that plugin evaluates operator-supplied Rego against
//! the build's IR graph, this plugin evaluates operator-supplied Rego against
//! the rendered output artifacts — the files the compiler emits (a Docker
//! Compose file, a CloudFormation template, any YAML or JSON render output).
//! The Rego engine is embedded in the guest, so the host runs no policy engine
//! of its own and carries no policy-language or output-format logic.
//!
//! Output-shape independence. The adapter is not tied to Kubernetes or to any
//! one render target. It parses each artifact's content as one or more YAML or
//! JSON documents (YAML is a superset of JSON, so a JSON template parses too)
//! and exposes the parsed documents to the policy alongside the raw content. A
//! policy therefore reasons over the structured render output of any YAML/JSON
//! target — Compose services, CloudFormation resources — with the same Rego it
//! would write against any structured document.
//!
//! Host-parsed artifacts. The host parses each artifact whose format the guest
//! does not read natively (HCL, for example) and carries the result on the
//! artifact as `tree`. The tree is the one document of that artifact, verbatim:
//! for a native Terraform file (a bare `.tf`) its shape is the host parser's, in
//! which each block body is an array, so a policy reads
//! `input.artifacts[_].documents[_].resource.<type>.<name>[_].<attr>` — for an
//! RDS instance, say,
//! `input.artifacts[_].documents[_].resource.aws_db_instance[_][_].allocated_storage`.
//! An artifact without a tree — Compose or CloudFormation YAML or JSON, a
//! `.tf.json`, an `.auto.tfvars.json` — is read from its content, as above. A
//! `.tftpl` is Terraform template text rather than standalone HCL, so the host
//! leaves it without a tree and, like any non-structured content, it surfaces
//! `parse_error`.
//!
//! Input mapping. The Rego `input` document is the render payload enriched with
//! the parsed documents:
//!
//!   - `input.artifacts[_].path`        — the artifact's output path.
//!   - `input.artifacts[_].content`     — the raw rendered text, verbatim.
//!   - `input.artifacts[_].documents`   — the parsed documents at that path, in
//!     document order: YAML/JSON documents for a YAML/JSON artifact, or the
//!     host's tree as the single document for an artifact that carries one.
//!   - `input.artifacts[_].parse_error` — present only when the content did not
//!     parse; carries the parser's message.
//!   - `input.sources`, `input.settings` — the attachment's own sources and
//!     settings, carried through verbatim.
//!
//! Each attached source is loaded as a Rego module; the attachment's `settings`
//! object becomes the Rego `data` document, so a policy reads an operator
//! tunable as `data.<key>`.
//!
//! Parse failures do not silently allow. When an artifact's content does not
//! parse as YAML/JSON, the adapter neither crashes nor drops the artifact: it
//! keeps the raw `content`, sets `documents` to an empty array, and records the
//! parser's message under `parse_error`. A policy that reasons over structured
//! documents sees no documents for that artifact, but the malformed artifact
//! stays visible — a policy can `deny` on `input.artifacts[_].parse_error` to
//! make a malformed render a hard failure. The adapter never decides an
//! unparseable artifact is compliant on the policy's behalf; surfacing it keeps
//! the decision with the policy.
//!
//! Which rule syntax a policy is written in. Rego is written in two rule
//! syntaxes, and this engine is configured to accept both, so a policy set
//! assembled before the current syntax existed evaluates alongside one written
//! today. Each module chooses for itself: a module in the current syntax
//! declares `import rego.v1` below its package declaration, and a module in the
//! older bracketed-head syntax declares nothing.
//!
//! A reference example rather than a production engine, and this is where the
//! difference bites. A module that parses as the current syntax while omitting
//! the import is read here in the older syntax, and the two can reach opposite
//! decisions from the same text — a rule body that never holds contributes no
//! decision under the current syntax and contributes one under the older syntax.
//! This example does not refuse such a module; it evaluates it. A guest an
//! operator attaches to a real build should refuse it instead, by name, telling
//! the author to add `import rego.v1` — the shipped governance guest does
//! exactly that, and the mechanism is the engine itself: a module written in the
//! older syntax is recognised by not parsing as the current one, so nothing
//! about the module's text has to be guessed at.
//!
//! Loud failure. When evaluating a rule fails — most commonly because the
//! policy calls a builtin the embedded engine does not implement — the plugin
//! returns an error rather than a verdict, exactly as the IR-stage plugin does.
//! The host surfaces that as a build fault naming the plugin, distinct from a
//! deny verdict, so "the engine cannot evaluate this policy" never reads as
//! "the policy allows the build".
//!
//! Authoring convention. A policy declares its decision rules in a Rego package
//! and exposes up to three collections of message strings — `deny` (each stops
//! the build), `warn` (each flags the build but lets it proceed), and `audit`
//! (each is recorded without affecting the outcome). Those three Rego rule names
//! are Rego's own; the adapter maps them onto the socket's three verdict
//! severities — `deny` lands as `halt`, `warn` as `warn`, `audit` as `info`.
//! Each collection is a set
//! or array of strings; an undefined rule contributes nothing, so a policy that
//! never populates `deny` allows the build. Every package the attached sources
//! declare is evaluated, so a policy may split its rules across packages.
//!
//! Determinism. The host hands the artifacts already sorted by path; the guest
//! walks them in that order and preserves document order within each artifact.
//! Rego set iteration is sorted, so identical input yields a byte-identical
//! verdict sequence.

use aggrega_abi::RenderPolicyInput;
use aggrega_pdk_rust::{
    SEVERITY_HALT, SEVERITY_INFO, SEVERITY_WARN,
    encode_descriptor, PluginDescriptor, PluginDescriptorMeta, PluginExport, PolicyOutput,
    Diagnostic, API_VERSION,
};
use extism_pdk::{plugin_fn, FnResult};
use regorus::Value;
use serde::Deserialize;
use serde_json::json;

/// The static `describe()` self-report: a `governance` plugin
/// for the `render-verdict` role, whose `verdict_render` export the host validates
/// before dispatch.
fn descriptor() -> PluginDescriptor {
    PluginDescriptor {
        abi_version: API_VERSION.to_string(),
        plugin_type: "governance".to_string(),
        description:
            "Evaluate operator-supplied Rego policies against the rendered YAML/JSON output artifacts with an embedded Rego engine."
                .to_string(),
        exports: vec![PluginExport {
            name: "verdict_render".to_string(),
            ..Default::default()
        }],
        metadata: Some(Box::new(PluginDescriptorMeta {
            author: "aggrega".to_string(),
            license: "Apache-2.0".to_string(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// The host calls `describe()` once at load to read the plugin's static
/// self-report before dispatching `verdict_render`.
#[plugin_fn]
pub fn describe() -> FnResult<String> {
    Ok(encode_descriptor(&descriptor()))
}

/// The host calls `verdict_render(input)` with the render-stage payload as
/// canonical CBOR and reads back the fired verdicts in the same encoding. A
/// malformed payload or an evaluation failure propagates as an error, which the
/// host surfaces as a build fault.
#[plugin_fn]
pub fn verdict_render(input: Vec<u8>) -> FnResult<Vec<u8>> {
    let out = evaluate(&input)?;
    Ok(out.encode_cbor()?)
}

/// evaluate decodes the render payload, wires the attached policies and the
/// parsed render output into the Rego engine, and collects the fired verdicts.
/// It returns an error for any genuine load or evaluation failure so the caller
/// surfaces a build fault; an undefined decision rule is not a failure and
/// simply contributes no verdict. A per-artifact parse failure is not an
/// evaluate-level error — it is surfaced to the policy as `parse_error` on the
/// artifact rather than allowed away.
fn evaluate(raw: &[u8]) -> anyhow::Result<PolicyOutput> {
    let payload = RenderPolicyInput::decode_cbor(raw)
        .map_err(|err| anyhow::anyhow!("reading the render-verdict payload: {err}"))?;

    let mut engine = regorus::Engine::new();
    // Accept the older rule syntax as well as the current one. The engine builds
    // a parser per module, so a module declaring `import rego.v1` is still read
    // in the current syntax whatever the engine-wide default is.
    engine.set_rego_v0(true);

    // Each attached source is a Rego module; content is the raw .rego text.
    for src in &payload.sources {
        engine.add_policy(src.path.clone(), src.content.clone())?;
    }

    // The attachment's settings object becomes the Rego data document.
    if let Some(settings) = &payload.settings {
        engine.add_data(Value::from_json_str(settings.get())?)?;
    }

    // The Rego input document is the payload enriched with each artifact's
    // parsed YAML/JSON documents, so a policy reasons over structured render
    // output rather than raw text.
    let input_doc = build_input(&payload);
    engine.set_input(Value::from_json_str(&input_doc.to_string())?);

    let mut results = Vec::new();
    for pkg in engine.get_packages()? {
        // Evaluate the package to its object once, then read its decision keys.
        // Reading keys off the evaluated object avoids probing rule names a
        // policy may not declare — an undeclared rule path is itself an error,
        // indistinguishable from a real failure, whereas an absent key is
        // simply an absent verdict. A genuine evaluation failure — most often
        // an unimplemented builtin — surfaces here and propagates as a build
        // fault rather than a silent allow.
        let obj = eval_package(&mut engine, &pkg)?;
        collect(&obj, "deny", SEVERITY_HALT, &mut results)?;
        collect(&obj, "warn", SEVERITY_WARN, &mut results)?;
        collect(&obj, "audit", SEVERITY_INFO, &mut results)?;
    }
    Ok(PolicyOutput {
        results,
        ..Default::default()
    })
}

/// build_input assembles the Rego input document: each artifact carries its
/// path, its raw content, and its parsed documents; the attachment's sources
/// and settings are carried through so the whole payload is visible to a policy.
fn build_input(payload: &RenderPolicyInput) -> serde_json::Value {
    let artifacts: Vec<serde_json::Value> = payload
        .artifacts
        .iter()
        .map(|artifact| {
            let mut entry = json!({
                "path": artifact.path,
                "content": artifact.content,
            });
            // An artifact the host parsed carries its tree; that tree is the one
            // document, verbatim. Any other artifact is YAML or JSON read from
            // its content.
            let parsed = match artifact.tree.as_deref() {
                Some(tree) => serde_json::from_str(tree.get())
                    .map(|doc| vec![doc])
                    .map_err(Into::into),
                None => parse_documents(&artifact.content),
            };
            match parsed {
                Ok(documents) => {
                    entry["documents"] = serde_json::Value::Array(documents);
                }
                Err(err) => {
                    // Keep the raw content and surface the parse failure; do not
                    // drop the artifact and do not treat it as compliant.
                    entry["documents"] = serde_json::Value::Array(Vec::new());
                    entry["parse_error"] = serde_json::Value::String(err.to_string());
                }
            }
            entry
        })
        .collect();

    let sources: Vec<serde_json::Value> = payload
        .sources
        .iter()
        .map(|source| json!({ "path": source.path, "content": source.content }))
        .collect();

    json!({
        "artifacts": artifacts,
        "sources": sources,
        "settings": settings_value(payload),
    })
}

/// parse_documents parses one artifact's content as a stream of YAML or JSON
/// documents (YAML is a superset of JSON, so a JSON template parses too),
/// returning them in document order. A null document — as a bare `---`
/// separator yields — carries nothing to reason over and is skipped. A parse
/// failure propagates so the caller can surface it as `parse_error` rather than
/// silently drop the artifact.
fn parse_documents(content: &str) -> anyhow::Result<Vec<serde_json::Value>> {
    let mut documents = Vec::new();
    for document in serde_yaml::Deserializer::from_str(content) {
        let value = serde_json::Value::deserialize(document)?;
        if value.is_null() {
            continue;
        }
        documents.push(value);
    }
    Ok(documents)
}

/// settings_value returns the attachment's settings as a JSON value for the
/// input document, or null when the attachment declares none.
fn settings_value(payload: &RenderPolicyInput) -> serde_json::Value {
    match &payload.settings {
        Some(raw) => serde_json::from_str(raw.get()).unwrap_or(serde_json::Value::Null),
        None => serde_json::Value::Null,
    }
}

/// eval_package evaluates a package reference to its object value. A reference
/// query yields a single result carrying a single expression; when the package
/// evaluates to no value the result is treated as undefined and contributes no
/// verdict.
fn eval_package(engine: &mut regorus::Engine, package: &str) -> anyhow::Result<Value> {
    let results = engine.eval_query(package.to_string(), false)?;
    Ok(results
        .result
        .first()
        .and_then(|r| r.expressions.first())
        .map(|e| e.value.clone())
        .unwrap_or(Value::Undefined))
}

/// collect reads one decision key off an evaluated package object and appends a
/// verdict of the given severity for each message it holds. An absent or
/// undefined key yields nothing; a key that is neither a set nor an array of
/// strings is a malformed policy and fails loudly.
///
/// `key` is the Rego decision-rule name the policy author wrote and `severity`
/// is the verdict severity it lands as. The two are separate arguments because
/// they belong to two vocabularies: the Rego side follows Rego's own naming for
/// a decision rule, and the verdict side reports from the closed set the socket
/// declares. This adapter is where one becomes the other.
fn collect(
    package_obj: &Value,
    key: &str,
    severity: &str,
    out: &mut Vec<Diagnostic>,
) -> anyhow::Result<()> {
    let obj = match package_obj.as_object() {
        Ok(o) => o,
        Err(_) => return Ok(()),
    };
    let value = match obj.get(&Value::from(key)) {
        Some(v) => v,
        None => return Ok(()),
    };
    if value == &Value::Undefined {
        return Ok(());
    }
    // A set (BTreeSet) iterates in a stable sorted order; an array preserves
    // author order. Either yields a deterministic verdict sequence.
    if let Ok(set) = value.as_set() {
        for msg in set {
            out.push(verdict(severity, msg)?);
        }
        return Ok(());
    }
    if let Ok(arr) = value.as_array() {
        for msg in arr {
            out.push(verdict(severity, msg)?);
        }
        return Ok(());
    }
    anyhow::bail!("policy key {key} must be a set or array of message strings")
}

/// verdict builds one Diagnostic from a message value, requiring the message
/// to be a string so a malformed collection surfaces loudly rather than as a
/// dropped or stringified verdict.
fn verdict(severity: &str, message: &Value) -> anyhow::Result<Diagnostic> {
    Ok(Diagnostic {
        severity: severity.to_string(),
        message: message.as_string()?.to_string(),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aggrega_abi::RenderedArtifact;

    // The rendered main.tf of the terraform-rds worked example, captured from a
    // live build of that example. Native HCL, not YAML or JSON — the host parses
    // it, and HOST_TREE_MAIN_TF is the tree it hands the guest.
    const RENDERED_MAIN_TF: &str = r####"# Aggrega build provenance
# aggrega.ai/aggregate-name: aggregate
# aggrega.ai/boundary-path: infra
# aggrega.ai/compiler-version: (devel)
# aggrega.ai/component-id: db
# aggrega.ai/environment: production
# aggrega.ai/provider: terraform
# aggrega.ai/provider-version: 0.4.0-97-g89c68d8
# aggrega.ai/recipe-uri: mariadb-rds:1.0.0
resource "aws_db_instance" "db" {
  identifier     = "db"
  engine         = "mariadb"
  engine_version = "11.4"
  port           = 3306

  ## ── Compute ──────────────────────────────────────────────
  instance_class = "db.t3.small"

  ## ── Storage ──────────────────────────────────────────────
  allocated_storage = 100
  storage_type      = "gp3"

  ## ── Database ─────────────────────────────────────────────
  db_name  = "appdb"
  username = "admin"

  ## Black-Box: RDS manages the password via Secrets Manager.
  manage_master_user_password = true

  ## ── HA ───────────────────────────────────────────────────
  multi_az = true

  ## ── Backup ───────────────────────────────────────────────
  backup_retention_period = 14

  ## ── Provider-specific overrides ──────────────────────────
}
"####;

    // Builds a one-artifact render payload plus a single Rego source, as the
    // canonical bytes the export boundary hands to evaluate.
    fn payload_bytes(artifact_path: &str, content: &str, rego: &str) -> Vec<u8> {
        let mut input = one_artifact_input(artifact_path, content);
        input.sources = vec![aggrega_abi::PolicySource {
            path: "policy.rego".to_string(),
            content: rego.to_string(),
        }];
        input.encode_cbor().expect("the payload encodes")
    }

    // Like payload_bytes, for the rendered main.tf carrying the host's tree.
    fn payload_bytes_main_tf(rego: &str) -> Vec<u8> {
        let mut input = one_artifact_input_with_tree(
            "infra/terraform/main.tf",
            RENDERED_MAIN_TF,
            HOST_TREE_MAIN_TF,
        );
        input.sources = vec![aggrega_abi::PolicySource {
            path: "policy.rego".to_string(),
            content: rego.to_string(),
        }];
        input.encode_cbor().expect("the payload encodes")
    }

    fn one_artifact_input(path: &str, content: &str) -> RenderPolicyInput {
        RenderPolicyInput {
            artifacts: vec![RenderedArtifact {
                path: path.to_string(),
                content: content.to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    // The tree the host's HCL parser returns for RENDERED_MAIN_TF's resource
    // block: each block body is an array of one object.
    const HOST_TREE_MAIN_TF: &str = r#"{"resource":{"aws_db_instance":{"db":[{"identifier":"db","engine":"mariadb","engine_version":"11.4","port":3306,"instance_class":"db.t3.small","allocated_storage":100,"storage_type":"gp3","db_name":"appdb","username":"admin","manage_master_user_password":true,"multi_az":true,"backup_retention_period":14}]}}}"#;

    // One-artifact input whose artifact carries the tree the host parsed.
    fn one_artifact_input_with_tree(path: &str, content: &str, tree: &str) -> RenderPolicyInput {
        let mut input = one_artifact_input(path, content);
        input.artifacts[0].tree = Some(
            serde_json::value::RawValue::from_string(tree.to_string()).expect("the tree is JSON"),
        );
        input
    }

    // An artifact that carries a tree reads its documents from the tree, whatever
    // its content says: the content here parses to a different value.
    #[test]
    fn documents_come_from_the_host_tree() {
        let input = one_artifact_input_with_tree(
            "infra/terraform/main.tf",
            "from_content: true\n",
            r#"{"from_tree":true}"#,
        );
        let doc = build_input(&input);
        let artifact = &doc["artifacts"][0];
        assert_eq!(artifact["documents"], json!([{"from_tree": true}]));
        assert!(artifact.get("parse_error").is_none(), "{artifact}");
    }

    // An artifact with no tree is read from its content, as YAML.
    #[test]
    fn native_content_is_read_when_no_tree() {
        let input = one_artifact_input("compose.yaml", "services:\n  web:\n    image: nginx\n");
        let doc = build_input(&input);
        assert_eq!(
            doc["artifacts"][0]["documents"],
            json!([{"services": {"web": {"image": "nginx"}}}])
        );
    }

    // A native .tf artifact carries the host's tree, with attribute types
    // preserved and each block body an array.
    #[test]
    fn native_tf_projects_to_terraform_shape() {
        let input = one_artifact_input_with_tree(
            "infra/terraform/main.tf",
            RENDERED_MAIN_TF,
            HOST_TREE_MAIN_TF,
        );
        let doc = build_input(&input);
        let artifact = &doc["artifacts"][0];
        assert!(
            artifact.get("parse_error").is_none(),
            "a well-formed .tf must not carry parse_error: {artifact}"
        );
        let db = &artifact["documents"][0]["resource"]["aws_db_instance"]["db"][0];
        assert_eq!(db["allocated_storage"], json!(100));
        assert_eq!(db["port"], json!(3306));
        assert_eq!(db["manage_master_user_password"], json!(true));
        assert_eq!(db["engine"], json!("mariadb"));
        // Exactly one document for the native .tf artifact: the host's tree.
        assert_eq!(artifact["documents"].as_array().unwrap().len(), 1);
    }

    // A policy reads a Terraform resource attribute out of the projected object
    // and fires a deny — the load-bearing end-to-end proof.
    #[test]
    fn deny_fires_on_projected_hcl_attribute() {
        let rego = r#"
package aggrega.render.tf

import rego.v1

deny contains msg if {
    some artifact in input.artifacts
    some document in artifact.documents
    some name
    storage := document.resource.aws_db_instance[name][_].allocated_storage
    storage > 50
    msg := sprintf("aws_db_instance %v allocated_storage %v exceeds the 50Gi ceiling", [name, storage])
}
"#;
        let out = evaluate(&payload_bytes_main_tf(rego))
            .expect("evaluate must succeed");
        assert_eq!(out.results.len(), 1, "exactly one deny should fire: {:?}", out.results);
        let v = &out.results[0];
        assert_eq!(v.severity, "halt");
        // The resource is addressed at resource.aws_db_instance.db, so the bound
        // name is "db" and the read attribute is 100.
        assert!(v.message.contains("db"), "message names the resource: {}", v.message);
        assert!(v.message.contains("100"), "message carries the read value: {}", v.message);
    }

    // A deny keyed on port == 3306 also fires, confirming the scalar
    // is a number the policy compares directly.
    #[test]
    fn deny_fires_on_projected_port() {
        let rego = r#"
package aggrega.render.tf.port

import rego.v1

deny contains msg if {
    some document in input.artifacts[_].documents
    document.resource.aws_db_instance[_][_].port == 3306
    msg := "database exposes the default MariaDB port 3306"
}
"#;
        let out = evaluate(&payload_bytes_main_tf(rego))
            .expect("evaluate must succeed");
        assert_eq!(out.results.len(), 1, "port deny should fire: {:?}", out.results);
        assert_eq!(out.results[0].message, "database exposes the default MariaDB port 3306");
    }

    // A malformed artifact does not silently allow: documents stays empty, parse_error
    // is set, and a policy denying on parse_error fires.
    #[test]
    fn malformed_content_preserves_parse_error() {
        // An unterminated flow mapping — not valid YAML.
        let bad = "services: {web: [\n";
        let input = one_artifact_input("compose.yaml", bad);
        let doc = build_input(&input);
        let artifact = &doc["artifacts"][0];
        assert_eq!(
            artifact["documents"].as_array().unwrap().len(),
            0,
            "malformed content yields no documents"
        );
        assert!(
            artifact["parse_error"].is_string(),
            "malformed content sets parse_error: {artifact}"
        );

        let rego = r#"
package aggrega.render.tf.malformed

import rego.v1

deny contains msg if {
    some artifact in input.artifacts
    artifact.parse_error
    msg := "render artifact failed to parse"
}
"#;
        let out = evaluate(&payload_bytes("compose.yaml", bad, rego))
            .expect("evaluate must succeed");
        assert_eq!(out.results.len(), 1, "parse_error deny should fire: {:?}", out.results);
        assert_eq!(out.results[0].message, "render artifact failed to parse");
    }

    // A .tf.json is already JSON: it stays on the YAML/JSON path and parses into
    // a {resource:...} object, as an artifact without a tree is read from content.
    #[test]
    fn tf_json_stays_on_yaml_json_path() {
        let json_tf = r#"{"resource":{"aws_db_instance":{"db":{"allocated_storage":100,"port":3306}}}}"#;
        let input = one_artifact_input("infra/terraform/main.tf.json", json_tf);
        let doc = build_input(&input);
        let artifact = &doc["artifacts"][0];
        assert!(
            artifact.get("parse_error").is_none(),
            "valid .tf.json must not carry parse_error: {artifact}"
        );
        let db = &artifact["documents"][0]["resource"]["aws_db_instance"]["db"];
        assert_eq!(db["allocated_storage"], json!(100));
        assert_eq!(db["port"], json!(3306));
    }

    // A .tftpl is template text, not standalone HCL: the host leaves it without a
    // tree, so it is read from content as YAML/JSON and surfaces parse_error like
    // any non-YAML/JSON content.
    #[test]
    fn tftpl_without_a_tree_surfaces_parse_error() {
        // Real Terraform template text (a %{ for } directive) — not standalone
        // HCL. It carries no tree, so it is read as YAML/JSON, where it does not
        // parse, and surfaces parse_error.
        let content = "%{ for ip in ips ~}\n${ip}:${port}\n%{ endfor ~}\n";
        let input = one_artifact_input("infra/terraform/user_data.tftpl", content);
        let doc = build_input(&input);
        let artifact = &doc["artifacts"][0];
        assert_eq!(
            artifact["documents"].as_array().unwrap().len(),
            0,
            ".tftpl carries no tree, so no resource documents: {artifact}"
        );
        assert!(
            artifact["parse_error"].is_string(),
            ".tftpl template text surfaces parse_error: {artifact}"
        );
    }

    // A body that never holds, collecting a literal message. Under the current
    // rule syntax it contributes no decision; under the older one it contributes
    // one, so the same text reaches opposite verdicts. The literal message keeps
    // the older reading from failing loudly, which would hide the behaviour
    // under test behind an engine error.
    const INVERTING_BODY: &str = "deny contains \"inverted\" if {\n    1 > 2\n}\n";

    // This example documents, and does not enforce, the import a module in the
    // current syntax declares: a module that parses as the current syntax while
    // omitting it is read in the older syntax and reaches the older verdict.
    #[test]
    fn a_module_without_the_import_is_evaluated_not_refused() {
        let rego = format!("package proof\n\n{INVERTING_BODY}");
        let out = evaluate(&payload_bytes_main_tf(&rego))
            .expect("the module evaluates");
        let seen: Vec<(&str, &str)> = out
            .results
            .iter()
            .map(|d| (d.severity.as_str(), d.message.as_str()))
            .collect();
        assert_eq!(seen, vec![("halt", "inverted")]);
    }

    // The same body under the import is read in the current syntax and reaches
    // no decision, which is the verdict the omitted import silently inverts.
    #[test]
    fn a_module_with_the_import_is_read_in_the_current_syntax() {
        let rego = format!("package proof\n\nimport rego.v1\n\n{INVERTING_BODY}");
        let out = evaluate(&payload_bytes_main_tf(&rego))
            .expect("the module evaluates");
        assert!(out.results.is_empty(), "no decision: {:?}", out.results);
    }
}
