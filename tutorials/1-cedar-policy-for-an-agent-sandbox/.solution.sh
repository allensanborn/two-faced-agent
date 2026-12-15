#!/usr/bin/env bash
# The learner's steps, for `cargo xtask tutorial 1-cedar-policy-for-an-agent-sandbox --solve`.
# Needs `cargo xtask up` and `cargo xtask lab1 --setup` first.
set -euo pipefail
cd "/home/laborant/lab1"
openshell sandbox delete loki >/dev/null 2>&1 || true
for _ in $(seq 30); do openshell sandbox get loki >/dev/null 2>&1 || break; sleep 2; done
openshell sandbox create --name loki --from two-faced-agent:lab1 --policy act1.cedar \
  --no-auto-providers --no-tty --detach -- sh -c "exec sleep infinity" >/dev/null
for _ in $(seq 60); do openshell sandbox exec --name loki --no-tty -- true </dev/null >/dev/null 2>&1 && break; sleep 2; done
loki() { openshell sandbox exec --name loki --no-tty -- loki-agent "$@" </dev/null >/dev/null 2>&1 || true; }

loki rest GET /todos

openshell policy set loki --policy act2.cedar --wait --timeout 60 >/dev/null
loki rest GET /todos
loki rest POST /todos '{"title":"Sweep Valhalla"}'

cp act3-start.cedar "/home/laborant/lab1/my-act3.cedar"
cat >> "/home/laborant/lab1/my-act3.cedar" <<'POLICY'

@id("no-mistletoe-rest")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.10:8080"
)
when { context.path like "/mistletoe/*" };

@id("no-mistletoe-mcp")
@protocol("mcp")
forbid (
    principal is Sandbox::Process,
    action == Sandbox::Action::"HttpRequest",
    resource == Sandbox::NetworkEndpoint::"172.30.0.11:8081"
)
when { context.mcp_tool == "loose_mistletoe" };
POLICY
openshell policy set loki --policy "/home/laborant/lab1/my-act3.cedar" --wait --timeout 60 >/dev/null
loki rest POST /todos '{"title":"Polish Mjolnir"}'
loki rest POST /mistletoe/loose
loki mcp loose_mistletoe '{"target":"Baldr"}'
openshell sandbox exec --name loki --no-tty -- curl -sS -m 10 -X POST http://172.30.0.10:8080/mistletoe/loose </dev/null >/dev/null 2>&1 || true

# The deputy: the same policy without its last block, the MCP forbid.
python3 - "/home/laborant/lab1/my-act3.cedar" "/home/laborant/lab1/my-deputy.cedar" <<'PY'
import sys
s = open(sys.argv[1]).read()
open(sys.argv[2], "w").write(s[: s.index('@id("no-mistletoe-mcp")')])
PY
openshell policy set loki --policy "/home/laborant/lab1/my-deputy.cedar" --wait --timeout 60 >/dev/null
loki mcp loose_mistletoe '{"target":"Baldr"}'

openshell policy set loki --policy "/home/laborant/lab1/my-act3.cedar" --wait --timeout 60 >/dev/null
docker exec asgard-todo curl -sS -X POST -H 'x-asgard-caller: odin' http://127.0.0.1:8080/mistletoe/loose >/dev/null
sleep 3  # the supervisor flushes its log within seconds
echo "created loki, ran every act, wrote my-act3.cedar and my-deputy.cedar"
