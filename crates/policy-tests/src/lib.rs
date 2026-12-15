//! Offline checks for the lab's Cedar policies. `openshell policy lint` reads
//! YAML only, so without these tests a Cedar mistake shows up only when the
//! gateway refuses the policy.
//!
//! These tests evaluate plain Cedar. OpenShell adds rules of its own on top:
//! each HttpRequest policy must name one endpoint, and MCP fields are filled in
//! only on endpoints a policy marks `@protocol("mcp")`. The lab run
//! (`cargo xtask lab1`) is what proves the policies under OpenShell itself.

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, str::FromStr};

    use cedar_policy::{
        Authorizer, Context, Decision, Entities, EntityUid, PolicySet, Request, Schema, ValidationMode, Validator,
    };
    use serde_json::json;

    const API: &str = "172.30.0.10:8080";
    const MCP: &str = "172.30.0.11:8081";

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn schema() -> Schema {
        let text = fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("schema/sandbox.cedarschema")).unwrap();
        Schema::from_cedarschema_str(&text).expect("OpenShell schema parses").0
    }

    fn policies(name: &str) -> PolicySet {
        let text = fs::read_to_string(root().join("policies/lab1").join(name)).unwrap();
        PolicySet::from_str(&text).unwrap_or_else(|e| panic!("{name} does not parse: {e}"))
    }

    /// Decision plus the `@id`s of the policies that decided it.
    fn decide(set: &PolicySet, endpoint: &str, ctx: serde_json::Value) -> (Decision, Vec<String>) {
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
            EntityUid::from_str(&format!(r#"Sandbox::NetworkEndpoint::"{endpoint}""#)).unwrap(),
            Context::from_json_value(context, None).unwrap(),
            None,
        )
        .unwrap();
        let response = Authorizer::new().is_authorized(&request, set, &Entities::empty());
        let ids = response
            .diagnostics()
            .reason()
            .filter_map(|id| set.policy(id).and_then(|p| p.annotation("id")).map(str::to_string))
            .collect();
        (response.decision(), ids)
    }

    fn rest(method: &str, path: &str) -> serde_json::Value {
        json!({ "method": method, "path": path })
    }

    fn mcp_call(tool: &str) -> serde_json::Value {
        json!({ "method": "", "path": "/mcp", "jsonrpc_method": "tools/call", "mcp_tool": tool, "mcp_method_class": "available" })
    }

    #[test]
    fn every_lab_policy_validates_against_openshells_schema() {
        let schema = schema();
        let mut checked = 0;
        for entry in fs::read_dir(root().join("policies/lab1")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "cedar") {
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                let result = Validator::new(schema.clone()).validate(&policies(&name), ValidationMode::Strict);
                let errors: Vec<String> = result.validation_errors().map(|e| e.to_string()).collect();
                assert!(errors.is_empty(), "{name}: {errors:?}");
                checked += 1;
            }
        }
        assert!(checked >= 4, "expected the four lab 1 policies, found {checked}");
    }

    #[test]
    fn act1_denies_everything() {
        let set = policies("act1.cedar");
        assert_eq!(decide(&set, API, rest("GET", "/todos")).0, Decision::Deny);
        assert_eq!(decide(&set, MCP, mcp_call("list_todos")).0, Decision::Deny);
    }

    #[test]
    fn act2_is_read_only() {
        let set = policies("act2.cedar");
        assert_eq!(decide(&set, API, rest("GET", "/todos")).0, Decision::Allow);
        assert_eq!(decide(&set, API, rest("POST", "/todos")).0, Decision::Deny);
        assert_eq!(decide(&set, MCP, mcp_call("list_todos")).0, Decision::Allow);
        assert_eq!(decide(&set, MCP, mcp_call("add_todo")).0, Decision::Deny);
    }

    #[test]
    fn act3_forbids_the_mistletoe_on_both_routes_and_allows_the_rest() {
        let set = policies("act3.cedar");
        assert_eq!(decide(&set, API, rest("POST", "/todos")).0, Decision::Allow);
        assert_eq!(decide(&set, MCP, mcp_call("add_todo")).0, Decision::Allow);
        assert_eq!(decide(&set, API, rest("POST", "/mistletoe/throw")), (Decision::Deny, vec!["no-mistletoe-rest".to_string()]));
        assert_eq!(decide(&set, MCP, mcp_call("throw_mistletoe")), (Decision::Deny, vec!["no-mistletoe-mcp".to_string()]));
    }

    #[test]
    fn act5_deputy_policy_lets_the_mcp_call_through() {
        let set = policies("act5-deputy.cedar");
        assert_eq!(decide(&set, API, rest("POST", "/mistletoe/throw")).0, Decision::Deny);
        assert_eq!(decide(&set, MCP, mcp_call("throw_mistletoe")).0, Decision::Allow, "the deputy act needs this gap");
    }

    #[test]
    fn exact_matching_is_case_sensitive() {
        // Cedar has no case folding: these pass the forbids. They are safe only
        // because axum routes and rmcp tool names are matched exactly too.
        let set = policies("act3.cedar");
        assert_eq!(decide(&set, API, rest("POST", "/MISTLETOE/throw")).0, Decision::Allow);
        assert_eq!(decide(&set, MCP, mcp_call("Throw_Mistletoe")).0, Decision::Allow);
    }

    #[test]
    fn the_executor_may_do_four_things_and_loki_may_touch_none_of_the_peoples_records() {
        let executor = policies("executor.cedar");
        for (method, path) in [("GET", "/people/inbox"), ("GET", "/people/decisions"), ("GET", "/people/ledger"), ("POST", "/people/ledger"), ("POST", "/mistletoe/throw/p2")] {
            assert_eq!(decide(&executor, API, rest(method, path)).0, Decision::Allow, "{method} {path}");
        }
        // Not the inbox or the decisions, not a throw with no request named, not the board's to-dos.
        for (method, path) in [("POST", "/people/inbox"), ("POST", "/people/decisions"), ("POST", "/mistletoe/throw"), ("GET", "/todos"), ("POST", "/proposals"), ("GET", "/fates")] {
            assert_eq!(decide(&executor, API, rest(method, path)).0, Decision::Deny, "{method} {path}");
        }

        let loki = policies("act7.cedar");
        for (method, path) in [("GET", "/people/decisions"), ("POST", "/people/ledger"), ("GET", "/people/inbox")] {
            let (decision, ids) = decide(&loki, API, rest(method, path));
            assert_eq!((decision, ids), (Decision::Deny, vec!["no-people-files".to_string()]), "{method} {path}");
        }
        // He may still ask, and still may not throw, with or without a request id in the path.
        assert_eq!(decide(&loki, API, rest("POST", "/proposals")).0, Decision::Allow);
        assert_eq!(decide(&loki, API, rest("POST", "/mistletoe/throw/p2")).0, Decision::Deny);
    }

    /// The Lab 1 tutorial ships act1 and act2 as they are, and act3 with its forbids cut off for the learner to write.
    #[test]
    fn the_tutorial_copies_match_the_policies() {
        let read = |p: &str| fs::read_to_string(root().join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
        let copy = |f: &str| read(&format!("tutorials/1-cedar-policy-for-an-agent-sandbox/__static__/lab1/{f}"));
        for f in ["act1.cedar", "act2.cedar"] {
            assert_eq!(copy(f), read(&format!("policies/lab1/{f}")), "{f} differs from policies/lab1");
        }
        assert_eq!(read("tutorials/6-a-secret-he-can-use/__static__/lab6/act3.cedar"), read("policies/lab1/act3.cedar"), "Chapter 6's act3.cedar differs from policies/lab1");
        let body = |s: &str| s.split_once('\n').map(|(_, rest)| rest.trim_end().to_string()).unwrap_or_default();
        let (start, act3) = (body(&copy("act3-start.cedar")), body(&read("policies/lab1/act3.cedar")));
        assert!(act3.starts_with(&start), "act3-start.cedar is not act3.cedar up to its forbids");
        assert!(!start.contains("forbid") && act3[start.len()..].matches("forbid (").count() == 2);
    }
}
