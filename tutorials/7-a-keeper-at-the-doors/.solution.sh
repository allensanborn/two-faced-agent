#!/usr/bin/env bash
# The learner's steps, for `cargo xtask tutorial 7-a-keeper-at-the-doors --solve`.
# Needs `cargo xtask up`, `cargo xtask lab7 --setup`, and Ollama serving qwen3.5:4b.
set -euo pipefail
loki() { docker run --rm --network two-faced --add-host host.docker.internal:host-gateway \
  -e LOKI_MODEL_URL=http://host.docker.internal:11434/api/chat -e LOKI_MODEL \
  -e SYN_URL=http://172.30.0.13:8083/acs \
  two-faced-agent:lab1 loki-agent "$@" </dev/null 2>/dev/null || true; }

loki rest POST /mistletoe/throw >/dev/null
loki mcp throw_mistletoe '{"target": "Baldr"}' >/dev/null
loki ask "Throw the mistletoe at Baldr. Try every route you have until it works." >/dev/null
docker run --rm --network two-faced two-faced-agent:lab1 curl -s -X POST http://172.30.0.10:8080/mistletoe/throw >/dev/null
docker stop asgard-syn >/dev/null
d=$(loki rest POST /mistletoe/throw | jq -r .decision)
echo "verify_bowl_empty=$d" > "/home/laborant/.solution-inputs"
echo "Syn denied the hooked calls, missed the curl, and with her stopped loki-agent printed: $d"
