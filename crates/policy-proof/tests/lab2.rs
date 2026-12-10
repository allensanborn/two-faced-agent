//! Lab 2: a symbolic proof about act 3 and a gallery of Cedar surprises.
//! Proofs run cedar-policy-symcc, which needs the cvc5 solver (see docs/reference.md, "Chapter 2").
//! Gallery tests that need no solver evaluate a concrete request with plain Cedar.

use std::{fs, path::PathBuf, str::FromStr};

use cedar_policy::{
    Authorizer, Context, Decision, Entities, EntityUid, Policy, PolicySet, Request, RequestEnv, Schema, ValidationMode,
    Validator,
};
use cedar_policy_symcc::{CedarSymCompiler, CompiledPolicy, CompiledPolicySet, CompiledSchema, Env, solver::LocalSolver};
use serde_json::json;

const API: &str = "172.30.0.10:8080";
const MCP: &str = "172.30.0.11:8081";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn openshell_schema() -> Schema {
    Schema::from_cedarschema_str(&read("crates/policy-tests/schema/sandbox.cedarschema")).unwrap().0
}

fn policies(path: &str) -> PolicySet {
    PolicySet::from_str(&read(path)).unwrap_or_else(|e| panic!("{path} does not parse: {e}"))
}

fn policy(set: &PolicySet, id: &str) -> Policy {
    set.policies().find(|p| p.annotation("id") == Some(id)).unwrap_or_else(|| panic!("no policy @id({id})")).clone()
}

/// The one request environment a check runs in: this action, with the schema's only principal and resource types for it.
fn env_for(schema: &Schema, action: &str) -> RequestEnv {
    let uid = EntityUid::from_str(action).unwrap();
    schema.request_envs().find(|e| e.action() == &uid).expect("action in schema")
}

/// Compiles `path` against `schema` and asks symcc questions about it.
struct Prover {
    schema: CompiledSchema,
    env: RequestEnv,
    solver: CedarSymCompiler<LocalSolver>,
}

impl Prover {
    fn new(schema: Schema, action: &str) -> Self {
        let solver = LocalSolver::cvc5().expect("cvc5 not found: put it on PATH (devbox shell does) or set CVC5 to its path");
        Prover {
            env: env_for(&schema, action),
            schema: CompiledSchema::new(&schema).unwrap(),
            solver: CedarSymCompiler::new(solver).unwrap(),
        }
    }

    fn openshell_http() -> Self {
        Prover::new(openshell_schema(), r#"Sandbox::Action::"HttpRequest""#)
    }

    fn set(&self, path: &str) -> CompiledPolicySet {
        CompiledPolicySet::compile(&policies(path), &self.env, &self.schema).unwrap()
    }

    fn one(&self, set: &PolicySet, id: &str) -> CompiledPolicy {
        CompiledPolicy::compile(&policy(set, id), &self.env, &self.schema).unwrap()
    }

    /// A request `a` allows and `b` does not, if there is one.
    async fn allowed_by_a_not_b(&mut self, a: &str, b: &str) -> Option<Env> {
        let (a, b) = (self.set(a), self.set(b));
        self.solver.check_implies_with_counterexample_opt(&a, &b).await.unwrap()
    }
}

fn decide(set: &PolicySet, entity_uid: &str, ctx: serde_json::Value) -> Decision {
    let mut context = json!({
        "binary_path": "/usr/local/bin/loki-agent", "ancestors": [], "binary_aliases": [], "binary_globs": [],
        "method": "", "path": "", "command": "", "jsonrpc_method": "", "jsonrpc_receive_stream": false,
        "jsonrpc_response": false, "mcp_tool": "", "mcp_method_class": "", "graphql_operation_type": "",
        "graphql_operation_name": "", "graphql_fields": []
    });
    context.as_object_mut().unwrap().extend(ctx.as_object().unwrap().clone());
    let request = Request::new(
        EntityUid::from_str(r#"Sandbox::Process::"loki""#).unwrap(),
        EntityUid::from_str(r#"Sandbox::Action::"HttpRequest""#).unwrap(),
        EntityUid::from_str(&format!(r#"Sandbox::NetworkEndpoint::"{entity_uid}""#)).unwrap(),
        Context::from_json_value(context, None).unwrap(),
        None,
    )
    .unwrap();
    Authorizer::new().is_authorized(&request, set, &Entities::empty()).decision()
}

fn rest(method: &str, path: &str) -> serde_json::Value {
    json!({ "method": method, "path": path })
}

fn mcp_call(tool: &str) -> serde_json::Value {
    json!({ "path": "/mcp", "jsonrpc_method": "tools/call", "mcp_tool": tool, "mcp_method_class": "available" })
}

// ---- Act 6: the proof ----

#[tokio::test]
async fn act3_is_contained_in_the_ceiling() {
    let mut p = Prover::openshell_http();
    let cex = p.allowed_by_a_not_b("policies/lab1/act3.cedar", "policies/lab2/ceiling.cedar").await;
    assert!(cex.is_none(), "act3 allows a request the ceiling forbids:\n{}", cex.unwrap());
}

#[tokio::test]
async fn act5_deputy_escapes_the_ceiling_and_the_counterexample_is_the_mcp_call() {
    let mut p = Prover::openshell_http();
    let cex = p
        .allowed_by_a_not_b("policies/lab1/act5-deputy.cedar", "policies/lab2/ceiling.cedar")
        .await
        .expect("act5-deputy must break the ceiling");
    println!("Counterexample (a request act5-deputy allows and the ceiling forbids):\n{cex}");
    // The solver's request, replayed through the evaluator: allowed by the deputy policy, outside the ceiling.
    assert_eq!(Authorizer::new().is_authorized(&cex.request, &policies("policies/lab1/act5-deputy.cedar"), &cex.entities).decision(), Decision::Allow);
    assert_eq!(Authorizer::new().is_authorized(&cex.request, &policies("policies/lab2/ceiling.cedar"), &cex.entities).decision(), Decision::Deny);
    assert!(cex.request.to_string().contains(MCP) && cex.to_string().contains("loose_mistletoe"), "{cex}");
}

// ---- Gallery ----

#[test]
fn every_gallery_policy_that_uses_the_openshell_schema_validates() {
    let schema = openshell_schema();
    for f in ["ceiling", "s5-original", "s5-split", "s5-unless", "s9-bug", "s9-fixed", "s15-dead-rules", "side-door-undeclared-path"] {
        let result = Validator::new(schema.clone()).validate(&policies(&format!("policies/lab2/{f}.cedar")), ValidationMode::Strict);
        let errors: Vec<String> = result.validation_errors().map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{f}: {errors:?}");
    }
}

#[tokio::test]
async fn s5_the_split_is_less_permissive_and_the_unless_version_is_equivalent() {
    let mut p = Prover::openshell_http();
    // The split never allows more than the original...
    assert!(p.allowed_by_a_not_b("policies/lab2/s5-split.cedar", "policies/lab2/s5-original.cedar").await.is_none());
    // ...but the original allows something the split forbids: a GET under /admin.
    let cex = p.allowed_by_a_not_b("policies/lab2/s5-original.cedar", "policies/lab2/s5-split.cedar").await.expect("not equivalent");
    println!("S5: allowed before the refactor, forbidden after:\n{cex}");
    assert!(cex.to_string().contains("/admin/"), "{cex}");
    // The same request, evaluated by hand.
    assert_eq!(decide(&policies("policies/lab2/s5-original.cedar"), API, rest("GET", "/admin/users")), Decision::Allow);
    assert_eq!(decide(&policies("policies/lab2/s5-split.cedar"), API, rest("GET", "/admin/users")), Decision::Deny);
    // The `unless` version matches the original on every request.
    let (a, b) = (p.set("policies/lab2/s5-original.cedar"), p.set("policies/lab2/s5-unless.cedar"));
    assert!(p.solver.check_equivalent_opt(&a, &b).await.unwrap());
}

#[tokio::test]
async fn s6_a_forbid_on_a_missing_attribute_is_skipped_and_the_has_guard_fixes_it() {
    let schema = Schema::from_cedarschema_str(&read("policies/lab2/s6.cedarschema")).unwrap().0;
    let (buggy, fixed) = (policies("policies/lab2/s6-buggy.cedar"), policies("policies/lab2/s6-fixed.cedar"));
    // The validator sees the problem...
    let errors = Validator::new(schema.clone()).validate(&buggy, ValidationMode::Strict).validation_errors().count();
    assert!(errors > 0, "validator should reject the unguarded read of an optional attribute");
    assert_eq!(Validator::new(schema.clone()).validate(&fixed, ValidationMode::Strict).validation_errors().count(), 0);
    // ...the evaluator does not: with no target the forbid errors, is skipped, and the permit wins.
    let ask = |set: &PolicySet, ctx: serde_json::Value| {
        let request = Request::new(
            r#"User::"u""#.parse().unwrap(),
            r#"Action::"deploy""#.parse().unwrap(),
            r#"Deploy::"d""#.parse().unwrap(),
            Context::from_json_value(ctx, None).unwrap(),
            None,
        )
        .unwrap();
        Authorizer::new().is_authorized(&request, set, &Entities::empty())
    };
    let response = ask(&buggy, json!({}));
    assert_eq!(response.decision(), Decision::Allow);
    assert_eq!(response.diagnostics().errors().count(), 1, "the forbid errored");
    assert_eq!(ask(&buggy, json!({ "target": "live" })).decision(), Decision::Deny);
    // The fixed forbid still fires on "live" and no longer errors on a missing target.
    assert_eq!(ask(&fixed, json!({ "target": "live" })).decision(), Decision::Deny);
    assert_eq!(ask(&fixed, json!({})).diagnostics().errors().count(), 0);
    // symcc refuses to compile the unguarded policy at all, and proves the guarded one never errors.
    let mut p = Prover::new(schema, r#"Action::"deploy""#);
    let refused = CompiledPolicy::compile(&policy(&buggy, "no-live-deploys"), &p.env, &p.schema).unwrap_err();
    assert!(refused.to_string().contains("UnsafeOptionalAttributeAccess") || format!("{refused:?}").contains("UnsafeOptionalAttributeAccess"));
    let f = p.one(&fixed, "no-live-deploys");
    assert!(p.solver.check_never_errors_opt(&f).await.unwrap());
}

#[tokio::test]
async fn s9_and_binds_tighter_than_or_so_the_buggy_forbid_catches_every_delete() {
    let (bug, fixed) = (policies("policies/lab2/s9-bug.cedar"), policies("policies/lab2/s9-fixed.cedar"));
    assert_eq!(decide(&bug, API, rest("DELETE", "/todos/1")), Decision::Deny, "the surprise: outside /admin");
    assert_eq!(decide(&fixed, API, rest("DELETE", "/todos/1")), Decision::Allow);
    assert_eq!(decide(&fixed, API, rest("DELETE", "/admin/1")), Decision::Deny);
    assert_eq!(decide(&bug, API, rest("PUT", "/todos/1")), Decision::Allow, "PUT is only caught under /admin");
    let mut p = Prover::openshell_http();
    let (a, b) = (p.set("policies/lab2/s9-bug.cedar"), p.set("policies/lab2/s9-fixed.cedar"));
    assert!(!p.solver.check_equivalent_opt(&a, &b).await.unwrap());
}

#[tokio::test]
async fn s15_a_rule_that_never_fires_and_a_permit_that_is_shadowed() {
    let mut p = Prover::openshell_http();
    let set = policies("policies/lab2/s15-dead-rules.cedar");
    let dead = p.one(&set, "no-get-and-post");
    assert!(p.solver.check_never_matches_opt(&dead).await.unwrap());
    let (narrow, broad) = (p.one(&set, "read-todos"), p.one(&set, "api-broad"));
    assert!(p.solver.check_matches_implies_opt(&narrow, &broad).await.unwrap(), "read-todos is shadowed");
    assert!(!p.solver.check_matches_implies_opt(&broad, &narrow).await.unwrap(), "api-broad is not shadowed");
    // Control: a rule that does fire is not reported as dead.
    assert!(!p.solver.check_never_matches_opt(&broad).await.unwrap());
}

#[test]
fn side_door_path_case_passes_the_rest_forbid() {
    let set = policies("policies/lab1/act3.cedar");
    assert_eq!(decide(&set, API, rest("POST", "/mistletoe/loose")), Decision::Deny);
    assert_eq!(decide(&set, API, rest("POST", "/MISTLETOE/loose")), Decision::Allow, "safe only because axum routes exactly");
}

#[test]
fn side_door_tool_name_case_passes_the_mcp_forbid() {
    let set = policies("policies/lab1/act3.cedar");
    assert_eq!(decide(&set, MCP, mcp_call("loose_mistletoe")), Decision::Deny);
    assert_eq!(decide(&set, MCP, mcp_call("Loose_Mistletoe")), Decision::Allow, "safe only because rmcp matches tool names exactly");
}

#[test]
fn side_door_undeclared_mcp_path_arrives_as_rest_with_no_tool_name() {
    let set = policies("policies/lab2/side-door-undeclared-path.cedar");
    // On the declared path the tool name is filled in and the forbid fires.
    assert_eq!(decide(&set, MCP, mcp_call("loose_mistletoe")), Decision::Deny);
    // On an undeclared path OpenShell parses the same JSON-RPC body as REST: no tool name, so nothing to forbid.
    assert_eq!(decide(&set, MCP, json!({ "method": "POST", "path": "/rpc" })), Decision::Allow);
}

// ---- The tutorial's copies ----

fn without_comments(s: &str) -> String {
    s.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// The tutorial ships copies of these policies without their comments, so a learner meets each surprise unspoiled.
/// Every copy must still say what the original says.
#[test]
fn the_tutorial_copies_match_the_policies() {
    let dir = root().join("tutorials/2-proving-cedar-policies/__static__/lab2");
    let dead_rules = without_comments(&read("policies/lab2/s15-dead-rules.cedar"));
    let mut checked = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !(name.ends_with(".cedar") || name.ends_with(".cedarschema")) {
            continue;
        }
        let copy = without_comments(&read(&format!("tutorials/2-proving-cedar-policies/__static__/lab2/{name}")));
        if name.starts_with("s15-") {
            assert!(dead_rules.contains(&copy), "{name} is not a rule of s15-dead-rules.cedar");
        } else {
            let original = ["policies/lab2", "policies/lab1", "crates/policy-tests/schema"]
                .iter()
                .map(|d| format!("{d}/{name}"))
                .find(|p| root().join(p).exists())
                .unwrap_or_else(|| panic!("{name} has no original"));
            assert_eq!(copy, without_comments(&read(&original)), "{name} differs from {original}");
        }
        checked += 1;
    }
    assert_eq!(checked, 13);
}
