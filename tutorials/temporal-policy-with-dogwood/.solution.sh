#!/usr/bin/env bash
# The learner's steps, for `cargo xtask tutorial temporal-policy-with-dogwood --solve`.
set -euo pipefail
cd "$HOME/lab4"
cp traces/n4-forged-urdr.log "$HOME/my-forgery.log"
sed 's/Asgard::Action::"Approve"::response{ callerPrincipal/Asgard::Action::"Approve"::response{ input.target: context.input.target, callerPrincipal/' \
  policy-target-forgetful.dw > "$HOME/my-policy.dw"
sed 's/2026-12-10T12:01:00Z/2026-12-10T13:00:00Z/' traces/n1-control.log > "$HOME/my-clock.log"
echo "wrote my-forgery.log, my-policy.dw and my-clock.log"
