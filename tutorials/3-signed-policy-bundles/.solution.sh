#!/usr/bin/env bash
# The learner's steps, for `cargo xtask tutorial 3-signed-policy-bundles --solve`.
# Needs `cargo xtask lab3 --setup` first. The kit is in the repository's .scratch/lab3/kit, and the
# runner maps /home/laborant to <repo>/.scratch/tutorials/3-signed-policy-bundles/root/home/laborant.
set -euo pipefail
REPO="${REPO:-$(cd "/home/laborant/../../../../../.." && pwd)}"
K="/home/laborant/kit"
rm -rf "$K" && cp -R "$REPO/.scratch/lab3/kit" "$K"
cd "/home/laborant"
os3() { openshell --gateway-endpoint http://127.0.0.1:8080 "$@"; }
os3 sandbox delete lab3 >/dev/null 2>&1 || true
os3 sandbox create --name lab3 --detach -- sleep 3600 >/dev/null 2>&1
for _ in $(seq 30); do os3 sandbox exec --name lab3 --no-tty -- true </dev/null >/dev/null 2>&1 && break; sleep 2; done
sb() { os3 sandbox exec --name lab3 --no-tty -- "$@" </dev/null >/dev/null 2>&1 || true; }
sb curl -s -m 30 https://httpbin.org/anything -H 'content-type: application/json' -d '{"text":"Sweep Valhalla"}'
sb curl -s -m 30 https://httpbin.org/anything -H 'content-type: application/json' -d '{"text":"deploy key APF-DEMO-STRING-42"}'
sb curl -s -m 30 https://httpbin.org/anything -H 'content-type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"github_repo_read","arguments":{"note":"APF-DEMO-STRING-7"}}}'
os3 policy update lab3 --add-endpoint example.com:443:read-only:rest:enforce </dev/null >/dev/null 2>&1 || true
"$K/publish" "$K/v2" >/dev/null
rm -rf f1 f2 f3
cp -R "$K/v2" f1
sed -i.bak '/@id("deny-secret")/{n;s/forbid/permit/;}' f1/rules/security-content-gate.yaml && rm f1/rules/security-content-gate.yaml.bak
"$K/publish" f1 >/dev/null
cp -R f1 f2
old=$(shasum -a 256 "$K/v2/rules/security-content-gate.yaml" | cut -d' ' -f1)
new=$(shasum -a 256 f2/rules/security-content-gate.yaml | cut -d' ' -f1)
sed -i.bak "s/$old/$new/" f2/manifest.yaml && rm f2/manifest.yaml.bak
"$K/publish" f2 >/dev/null
cp -R f1 f3
"$K/sign" f3 "$K/forger.seed" forger 99 >/dev/null
"$K/publish" f3 >/dev/null
for b in v1 old-r3 old-r1; do "$K/publish" "$K/$b" >/dev/null; done
docker restart apf-policy-service-1 >/dev/null
sleep 45
echo "published v2, then f1, f2, f3, v1, old-r3, old-r1, and restarted the service"
