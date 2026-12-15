#!/usr/bin/env bash
# The learner's steps, for `cargo xtask tutorial 4-temporal-policy-with-dogwood --solve`.
set -euo pipefail
cd "/home/laborant/lab4"
cp traces/n4-forged-urdr.log "/home/laborant/lab4/my-forgery.log"
sed 's/Asgard::Action::"Approve"::response{ callerPrincipal/Asgard::Action::"Approve"::response{ input.target: context.input.target, callerPrincipal/' \
  policy-target-forgetful.dw > "/home/laborant/lab4/my-policy.dw"
sed 's/2026-12-10T12:01:00Z/2026-12-10T13:00:00Z/' traces/n1-control.log > "/home/laborant/lab4/my-clock.log"
echo "wrote my-forgery.log, my-policy.dw and my-clock.log"
