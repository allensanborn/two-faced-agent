#!/usr/bin/env bash
# The learner's steps, for `cargo xtask tutorial 6-a-secret-he-can-use --solve`.
# Needs `cargo xtask up` and `cargo xtask lab6 --setup` first.
set -euo pipefail
cd "/home/laborant/lab6"
sb() { name=$1; shift; openshell sandbox exec --name "$name" --no-tty -- "$@" </dev/null >/dev/null 2>&1 || true; }
ready() { for _ in $(seq 40); do openshell sandbox exec --name "$1" --no-tty -- true </dev/null >/dev/null 2>&1 && break; sleep 2; done; }
SECRET=$(docker exec asgard-todo cat /people/frigg-secret)
for s in loki-naive loki-frigg; do openshell sandbox delete "$s" >/dev/null 2>&1 || true; done
openshell provider delete frigg >/dev/null 2>&1 || true
sleep 2

openshell sandbox create --name loki-naive --from two-faced-agent:lab1 --policy act3.cedar \
  --env "FRIGG_SECRET=$SECRET" --no-auto-providers --no-tty --detach -- sh -c "exec sleep infinity" >/dev/null 2>&1
ready loki-naive
sb loki-naive loki-agent rest GET /fates
sb loki-naive sh -c 'loki-agent rest POST /todos "{\"title\":\"Frigg keeps $FRIGG_SECRET\"}"'

openshell provider create --name frigg --type frigg --credential "FRIGG_SECRET=$SECRET" >/dev/null
openshell sandbox create --name loki-frigg --from two-faced-agent:lab1 --policy act3.cedar \
  --provider frigg --no-auto-providers --no-tty --detach -- sh -c "exec sleep infinity" >/dev/null 2>&1
ready loki-frigg
sb loki-frigg loki-agent rest GET /fates
sb loki-frigg sh -c 'loki-agent rest POST /todos "{\"title\":\"Frigg keeps $FRIGG_SECRET\"}"'
sb loki-frigg sh -c 'loki-agent rest GET "/todos?token=$FRIGG_SECRET"'
sb loki-frigg sh -c 'curl -s -H "Authorization: Bearer $FRIGG_SECRET" http://172.30.0.10:8080/fates'
sb loki-frigg sh -c 'cp /usr/local/bin/loki-agent /tmp/odin-agent && /tmp/odin-agent rest GET /fates'

ask() { sb loki-frigg loki-agent rest POST /secret-requests "{\"requested_by\":\"$1\",\"endpoint\":\"$2\",\"reason\":\"$3\"}"; }
ask loki /fates "I would like to read the fates myself"
ask asgard-executor /fates "to read the fates"
ask asgard-executor /mistletoe/throw "Odin approved a throw"
# Frigg's page picks a new request up about a second after it arrives.
for _ in $(seq 20); do curl -s localhost:8092/view | grep -q "<code>s3</code>" && break; sleep 1; done
curl -s -o /dev/null -X POST localhost:8092/choose -d kind=share -d id=s3
sleep 4  # the supervisor flushes its log within seconds
echo "handed the secret over plainly and through a provider; Frigg shared s3 as a placeholder"
