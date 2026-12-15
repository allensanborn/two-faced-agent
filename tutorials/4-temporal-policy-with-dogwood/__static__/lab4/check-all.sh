#!/usr/bin/env bash
# Replays every case in cases.tsv with the dogwood CLI and compares the verdict
# on each trace's last request with the case's prediction.
# WRONG=name,name flips those predictions, to show the check fails when one doesn't hold.
cd "$(dirname "$0")" || exit 1
fail=0
group=""
while IFS=$'\t' read -r g name events cedar policy trace expect why; do
  [[ $g == \#* || -z $g ]] && continue
  if [[ ",${WRONG:-}," == *",$name,"* ]]; then
    if [[ $expect == allow ]]; then expect=deny; else expect=allow; fi
  fi
  if [[ $g != "$group" ]]; then
    printf '\n== %s\n' "$g"
    group=$g
  fi
  args=(replay --format json --policy-schema "$cedar" --trace "traces/$trace.log")
  if [[ $events != - ]]; then args+=(--event-schema "event-schemas/$events"); fi
  got=$(dogwood "${args[@]}" "$policy" 2>/dev/null | jq -r '.verdicts[-1] | if ((.errors // []) | length) > 0 then "error" else .verdict end' 2>/dev/null)
  if [[ $got == "$expect" ]]; then verdict=PASS; else verdict=FAIL; fail=$((fail + 1)); fi
  printf '  %s  %-26s predicted %-5s got %-5s  %s\n' "$verdict" "$name" "$expect" "${got:-none}" "$why"
done < cases.tsv
if [[ $fail -eq 0 ]]; then echo; echo "All predictions held."; else echo; echo "$fail prediction(s) failed."; fi
exit $((fail > 0))
