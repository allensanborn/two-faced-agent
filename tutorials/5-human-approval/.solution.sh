#!/usr/bin/env bash
# The learner's steps, for `cargo xtask tutorial 5-human-approval --solve`.
# Needs `cargo xtask up` and `cargo xtask act7 --setup` first.
set -euo pipefail
loki() { openshell sandbox exec --name loki-odin --no-tty -- loki-agent "$@" </dev/null >/dev/null 2>&1 || true; }
propose() { loki rest POST /proposals '{"action":"ThrowMistletoe","target":"practice","requested_by":"loki","on_behalf_of":null}'; }
# Odin's page picks a new request up about a second after it arrives; a choice sent before that is ignored.
odin() { for _ in $(seq 20); do curl -s localhost:8090/view | grep -q "<code>$2</code>" && break; sleep 1; done
  curl -s -o /dev/null -X POST localhost:8090/choose -d "kind=$1" -d "id=$2" -d "reason=Not today"; }

loki rest POST /mistletoe/throw
propose; odin reject p1
propose; odin approve p2
sleep 6

docker exec asgard-todo sh -c 'grep Approved /people/decisions.jsonl | tail -1 >> /people/decisions.jsonl'
openshell sandbox stop executor >/dev/null
openshell sandbox start executor >/dev/null
sleep 8

openshell sandbox stop executor >/dev/null
propose; odin approve p3
sleep 2
docker exec asgard-todo sh -c \
  "tail -1 /people/inbox.jsonl | sed 's/\"target\":\"practice\"/\"target\":\"baldr\"/' >> /people/inbox.jsonl"
openshell sandbox start executor >/dev/null
sleep 8  # the executor reads the board every two seconds, and the supervisor flushes its log within seconds
echo "Loki was denied and proposed; Odin rejected p1, approved p2 and p3; p3 was retargeted after approval"
