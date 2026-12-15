#!/usr/bin/env bash
# The learner's steps, for `cargo xtask tutorial 2-proving-cedar-policies --solve`.
set -euo pipefail
cd "/home/laborant/lab2"
sed 's/when { context.method == "DELETE" || context.method == "PUT" \&\& context.path like "\/admin\/\*" };/when { (context.method == "DELETE" || context.method == "PUT") \&\& context.path like "\/admin\/*" };/' \
  s9-bug.cedar > "/home/laborant/lab2/my-s9.cedar"
sed 's/when { context.target == "live" };/when { context has target \&\& context.target == "live" };/' \
  s6-buggy.cedar > "/home/laborant/lab2/my-s6.cedar"
grep -q '(context.method' "/home/laborant/lab2/my-s9.cedar"
grep -q 'context has target' "/home/laborant/lab2/my-s6.cedar"
echo "wrote my-s9.cedar and my-s6.cedar"
