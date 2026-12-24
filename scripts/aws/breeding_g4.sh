#!/usr/bin/env bash
# breeding_g4.sh — G4 of docs/breeding_plan.md, run ON THE BOX by
# `eval_ec2.sh --script` (from ~/ecad, NAME set): `improve` first, for the
# CPU each board's others are stopped at, then `improve-more` and `breed`
# with three seeds, all four at once so each is under the same load.
# It also runs on this machine, from the repo.
#
#   $NAME         improve          $NAME-s1 -s2 -s3   breed, a seed each
#   $NAME-more    improve-more
#
# SPLIT (core) picks the boards, or ONLY names them, commas between. SEEDS
# ("1 2 3"), JOBS (a core each) and LIMIT (1500 s for `improve`, which the
# others follow) make it smaller. Read with
# `ecad-eval compare $NAME-more $NAME-s1 --router breed
#  --base-router improve-more --at-cpu 3 --cpu-of $NAME`.

set -euo pipefail
: "${NAME:?}"
SPLIT="${SPLIT:-core}"
EVAL="${EVAL:-./target/release/ecad-eval}"
# After spot took the box: what was pulled is there, and only the rest runs.
AGAIN=()
[ "${RESUME:-0}" = 0 ] || AGAIN=(--resume)
SEEDS="${SEEDS:-1 2 3}"
JOBS="${JOBS:-$(nproc)}"
LIMIT="${LIMIT:-1500}"
EACH=$(( JOBS / (1 + $(wc -w <<<"$SEEDS")) ))
[ "$EACH" -ge 1 ] || EACH=1
WHICH=(--split "$SPLIT")
[ -z "${ONLY:-}" ] || WHICH=(--boards "$ONLY")
SETTINGS="$(mktemp -d)"
trap 'rm -rf "$SETTINGS"' EXIT

"$EVAL" run --name "$NAME" --routers improve "${WHICH[@]}" \
    --jobs "$JOBS" --threads 1 --limit "$LIMIT" --pictures all ${AGAIN[@]+"${AGAIN[@]}"}

# Those it finished; the rest have no CPU time to be stopped at.
BOARDS="$(python3 - "evals/$NAME/results.jsonl" <<'PY'
import json, sys
lines = [json.loads(l) for l in open(sys.argv[1])]
print(",".join(sorted(l["board"] for l in lines if l["status"] == "ok")))
PY
)"
[ -n "$BOARDS" ] || { echo "improve finished no board" >&2; exit 1; }

# run_to <name> <router> [flag…]: to a little past 3 × improve's CPU.
run_to() {
    local name="$1" router="$2"; shift 2
    "$EVAL" run --name "$name" --routers "$router" --boards "$BOARDS" \
        --jobs "$EACH" --threads 1 --pictures all --limit $(( LIMIT * 18 / 5 )) \
        --at-cpu 3.05 --cpu-of "$NAME" \
        ${AGAIN[@]+"${AGAIN[@]}"} "$@"
}

PIDS=()
run_to "$NAME-more" improve-more & PIDS+=($!)
for seed in $SEEDS; do
    echo "{\"breed\":{\"seed\":$seed}}" > "$SETTINGS/seed$seed.json"
    run_to "$NAME-s$seed" breed --settings "$SETTINGS/seed$seed.json" & PIDS+=($!)
done
RC=0
for pid in "${PIDS[@]}"; do wait "$pid" || RC=1; done
exit "$RC"
