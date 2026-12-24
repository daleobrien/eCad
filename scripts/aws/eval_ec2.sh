#!/usr/bin/env bash
# eval_ec2.sh — rent one CPU box on EC2 spot (Melbourne first), run
# `ecad-eval run` on it, bring the results home as they come, and give the
# machine back. E1c of docs/evals.md.
#
# One rule above all: the instance dies. When the run ends, when a step
# fails, on Ctrl-C, when the local watchdog fires (--hours) — and, if this
# laptop goes away, on its own: it boots with a shutdown timer of --hours
# plus one, and shutdown means terminate.
#
# What it does:
#   0. pick a region (Melbourne, then Sydney), skipping any without the
#      image, the type or the spot vCPU quota; price spot per zone
#   1. key pair (Melbourne -> DaleMelbourne, Sydney -> DaleSydney, else
#      an ephemeral one) and a security group with port 22 from this
#      machine's address only
#   2. launch one-time spot, terminate on interruption and on shutdown
#   3. upload the working tree (tracked files as they are on disk) and,
#      with --resume, the results pulled so far
#   4. setup/eval.sh: packages, rustup, the corpus at this machine's
#      corpus commit, `cargo build --release -p ecad-eval`
#   5. start `ecad-eval run --name <name> <eval-args>` under nohup
#   6. every --pull-every seconds, pull evals/<name>/ into this repo's
#      own evals/<name>/ (git-ignored; where `compare` finds it)
#   7. on the way out, whatever the way: pull once more, terminate,
#      cancel the spot request, delete an ephemeral key, defer the
#      security group (lib/pending_sg.sh)
#
# Usage:
#   ./scripts/aws/eval_ec2.sh --name smoke --type c8g.4xlarge --hours 1 \
#       --eval-args '--boards a,b --steps 600'
#   ./scripts/aws/eval_ec2.sh --name full --hours 30 --eval-args '--jobs 64'
#   ./scripts/aws/eval_ec2.sh --name full --hours 30 --resume ...  # after spot
#                                    # took the box: uploads what was pulled
#                                    # and runs `ecad-eval run --resume`
#   ./scripts/aws/eval_ec2.sh --sweep-only   # retry deferred security groups
#
#   ./scripts/aws/eval_ec2.sh --name g4-core --type c8g.24xlarge --hours 6 \
#       --script scripts/aws/breeding_g4.sh   # several runs on one box
#
# --script FILE: a bash script from this machine (it needn't be tracked)
#   run on the box, from ~/ecad with NAME set, in place of step 5's one
#   run. Its runs' names must start with NAME: those are pulled. Needs
#   --type; not with --eval-args. With --resume those pulled go up again
#   and FILE gets RESUME=1, to pass `--resume` to each of its runs.
#
# Flags: --name N, --eval-args '…', --script FILE, --hours H (watchdog; deadman H+1),
#   --type T (else the smallest c8g with a vCPU per job; see
#   pick_type), --region R / --regions "R1 R2", --on-demand,
#   --pull-every S (300), --resume, --keep, --yes, --ubuntu V (26.04),
#   --volume-gb G (40), --ssh-cidr C, --key-name K --key-file F,
#   --ephemeral-key, --sweep-only.
#
# Needs: awscli v2 with credentials, ssh, scp, git, and ECAD_CORPUS (a git
# clone of punkfab/pcb-corpus: its commit is the one the box checks out).

set -euo pipefail
cd "$(dirname "$0")/../.."
REPO="$PWD"
LIB="$REPO/scripts/aws/lib"
. "$LIB/common.sh"
. "$LIB/pending_sg.sh"
. "$LIB/region.sh"
. "$LIB/pricing.sh"
. "$LIB/ec2.sh"
. "$LIB/upload.sh"

# ── options ───────────────────────────────────────────────────────────
REGION_CANDIDATES="${ECAD_EC2_REGIONS:-ap-southeast-4 ap-southeast-2}"
REGION=""
PRICE_GROUP=""          # list order is the preference: Melbourne first
ITYPE="c8g.24xlarge"    # Graviton4, 96 vCPUs, 192 GiB; pick_type sizes it
TYPE_EXPLICIT=0
AMI=""
UBUNTU="26.04"
VOLUME_GB=40
NAME=""
EVAL_ARGS=""
SCRIPT=""
HOURS=2
PULL_EVERY=300
SPOT=1
RESUME=0
SSH_CIDR=""
KEY_NAME="${ECAD_EC2_KEY_NAME:-DaleMelbourne}"
KEY_FILE="${ECAD_EC2_KEY_FILE:-$HOME/.ssh/DaleMelbourne.pem}"
KEY_EXPLICIT=0
ASSUME_YES=0
KEEP=0
SWEEP_ONLY=0

while [ $# -gt 0 ]; do
    case "$1" in
        --name)        NAME="$2"; shift ;;
        --eval-args)   EVAL_ARGS="$2"; shift ;;
        --script)      SCRIPT="$2"; shift ;;
        --hours)       HOURS="$2"; shift ;;
        --pull-every)  PULL_EVERY="$2"; shift ;;
        --region|--regions) REGION_CANDIDATES="$2"; shift ;;
        --spot)        SPOT=1 ;;
        --on-demand)   SPOT=0 ;;
        --type)        ITYPE="$2"; TYPE_EXPLICIT=1; shift ;;
        --ami)         AMI="$2"; shift ;;
        --ubuntu)      UBUNTU="$2"; shift ;;
        --volume-gb)   VOLUME_GB="$2"; shift ;;
        --ssh-cidr)    SSH_CIDR="$2"; shift ;;
        --key-name)    KEY_NAME="$2"; KEY_EXPLICIT=1; shift ;;
        --key-file)    KEY_FILE="$2"; KEY_EXPLICIT=1; shift ;;
        --ephemeral-key) KEY_NAME=""; KEY_FILE=""; KEY_EXPLICIT=0 ;;
        --resume)      RESUME=1 ;;
        --keep)        KEEP=1 ;;
        --sweep-only)  SWEEP_ONLY=1 ;;
        -y|--yes)      ASSUME_YES=1 ;;
        -h|--help)     sed -n '2,/^set -euo/p' "$0" | sed -E 's/^#[[:space:]]?//;$d'; exit 0 ;;
        *) echo "$0: unknown flag $1" >&2; exit 2 ;;
    esac
    shift
done

require_uint "$HOURS" --hours
require_uint "$PULL_EVERY" --pull-every
[ "$HOURS" -ge 1 ] || die "--hours must be at least 1"
TIMEOUT=$(( HOURS * 3600 ))     # local watchdog, seconds
DEADMAN=$(( HOURS * 60 + 60 ))  # in-instance self-destruct, minutes

SPOT_WANTED="$SPOT"
require_tools aws ssh scp git tar

RUNID="$(date +%Y%m%d-%H%M%S)"
TAG="ecad-eval-$RUNID"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/ecad-ec2-XXXXXX")"
KEYFILE=""
INSTANCE_ID=""
SG_ID=""
SG_INTERNAL=0
ONDEMAND=""
SPOT_AZS=""
KEY_EPHEMERAL=0
WATCHDOG=""
STARTED=$(date +%s)
ITYPES="$ITYPE"
IROLES=""
REMOTE=""
AWSC=()                 # set once a region is chosen
# Where this repo's own runs go (git-ignored), so `compare` finds the
# pulled one beside them; ecad-eval writes there on the box too.
LOCAL_EVAL="$REPO/evals"

# ── pulling the results home ──────────────────────────────────────────
# Best-effort and repeatable: called every --pull-every seconds and once
# on the way out. Streams evals/<name>/ as a tarball and unpacks it
# over the local copy, so the local copy is never behind by more than one
# pull. A failed pull leaves the previous one in place.
pull_results() {
    [ -n "$REMOTE" ] || return 0
    mkdir -p "$LOCAL_EVAL"
    rsh "cd ~/ecad/evals && tar -czf - '$NAME'* 2>/dev/null" \
        > "$WORK/pull.tar.gz" 2>/dev/null || true
    [ -s "$WORK/pull.tar.gz" ] || return 1
    tar -xzf "$WORK/pull.tar.gz" -C "$LOCAL_EVAL" 2>/dev/null || true
    rsh 'cat ~/eval.log 2>/dev/null' > "$LOCAL_EVAL/$NAME/ec2-eval.log" 2>/dev/null || true
    cp "$WORK/setup.log" "$LOCAL_EVAL/$NAME/ec2-setup.log" 2>/dev/null || true
}

# The lines written so far, over every pass's results file.
lines_done() {
    if [ -n "$SCRIPT" ]; then
        cat "$LOCAL_EVAL/$NAME"*/results*.jsonl 2>/dev/null | wc -l | tr -d ' '
        return
    fi
    cat "$LOCAL_EVAL/$NAME"/results*.jsonl 2>/dev/null | wc -l | tr -d ' '
}

# ── cleanup ───────────────────────────────────────────────────────────
# Every exit path. Each step on its own: a failed pull or security-group
# delete must never skip the terminate.
cleanup() {
    local rc=$?
    trap - EXIT INT TERM
    # Its sleep first: killing the subshell alone leaves the sleep behind.
    if [ -n "$WATCHDOG" ]; then
        pkill -P "$WATCHDOG" 2>/dev/null || true
        kill "$WATCHDOG" 2>/dev/null || true
    fi

    if [ -n "$REMOTE" ]; then
        say "Pulling results"
        if pull_results; then
            info "$(lines_done) lines in $LOCAL_EVAL/$NAME"
        else
            warn "could not pull — what was pulled before is in $LOCAL_EVAL/$NAME"
        fi
    fi

    if [ -n "$INSTANCE_ID" ]; then
        if [ "$KEEP" = 1 ]; then
            say "Leaving $INSTANCE_ID running (--keep)"
            warn "you are being billed. Terminate with:"
            warn "  aws ec2 terminate-instances --region $REGION --instance-ids $INSTANCE_ID"
            warn "it will self-terminate after ${DEADMAN} minutes regardless."
            info "ssh -i $KEYFILE ubuntu@${PUBLIC_IP:-<ip>}"
            [ -n "$SG_ID" ] && defer_security_group "$SG_ID" "$REGION"
            exit "$rc"
        fi
        say "Terminating $INSTANCE_ID"
        "${AWSC[@]}" ec2 terminate-instances --instance-ids "$INSTANCE_ID" \
            --query 'TerminatingInstances[].CurrentState.Name' 2>&1 | sed 's/^/   /' || \
            warn "terminate call failed — CHECK THE CONSOLE for $INSTANCE_ID"
    fi
    cancel_spot_requests ${INSTANCE_ID:+"$INSTANCE_ID"} || warn "spot request cleanup failed"
    [ -n "$SG_ID" ] && defer_security_group "$SG_ID" "$REGION"
    if [ "$KEY_EPHEMERAL" = 1 ] && [ -n "$KEY_NAME" ]; then
        "${AWSC[@]}" ec2 delete-key-pair --key-name "$KEY_NAME" >/dev/null 2>&1 \
            && info "deleted key pair $KEY_NAME" || warn "could not delete key pair $KEY_NAME"
    fi
    rm -rf "$WORK"
    info "elapsed: $(( ($(date +%s) - STARTED) / 60 )) min of $ITYPE time"
    exit "$rc"
}
trap cleanup EXIT INT TERM

sweep_pending_security_groups
if [ "$SWEEP_ONLY" = 1 ]; then
    report_pending_security_groups
    exit 0
fi

# ── checks while the bill is zero ─────────────────────────────────────
[ -n "$NAME" ] || die "--name is required (the run's folder under evals/)"
case "$NAME" in *[!A-Za-z0-9._-]*) die "--name may hold letters, digits, . _ - only" ;; esac
[ -n "${ECAD_CORPUS:-}" ] || die "ECAD_CORPUS is not set (a clone of punkfab/pcb-corpus)"
CORPUS_COMMIT="$(git -C "$ECAD_CORPUS" rev-parse HEAD 2>/dev/null)" \
    || die "ECAD_CORPUS ($ECAD_CORPUS) is not a git clone"
case " $EVAL_ARGS " in
    *" --name "*|*" --corpus "*) die "--eval-args must not set --name or --corpus: this script does" ;;
esac
if [ -n "$SCRIPT" ]; then
    [ -f "$SCRIPT" ] || die "--script: no file $SCRIPT"
    bash -n "$SCRIPT" || die "--script: $SCRIPT doesn't parse"
    [ -z "$EVAL_ARGS" ] || die "--script and --eval-args: give one"
    [ "$TYPE_EXPLICIT" = 1 ] || die "--script needs --type"
    for was in "$LOCAL_EVAL/$NAME"*; do
        [ "$RESUME" = 1 ] || [ ! -e "$was" ] || die "$was exists: pick another --name"
    done
fi
ASKED_ARGS="$EVAL_ARGS"     # as given, for the --resume hint
if [ "$RESUME" = 1 ]; then
    [ -f "$LOCAL_EVAL/$NAME/run.json" ] || die "--resume: no $LOCAL_EVAL/$NAME/run.json to carry on from"
    EVAL_ARGS="$EVAL_ARGS --resume"
elif [ -e "$LOCAL_EVAL/$NAME" ]; then
    die "$LOCAL_EVAL/$NAME exists: pick another --name, or --resume it"
fi
# ── the box's size, from the jobs it will run at once ─────────────────
# A value of `ecad-eval run`'s flag $1 in --eval-args, else $2.
eval_arg() {
    local want="--$1" prev="" w
    set -f
    for w in $ASKED_ARGS; do
        [ "$prev" = "$want" ] && { set +f; printf '%s' "$w"; return; }
        prev="$w"
    done
    set +f
    printf '%s' "$2"
}
# Words in a comma list.
count_list() { printf '%s' "$1" | tr ',' '\n' | grep -c .; }
# Boards in a split of the committed splits.json (an id a line in its list).
count_split() {
    awk -v want="\"$1\": [" 'index($0, want) { on = 1; next }
        on && /]/ { exit } on { n++ } END { print n + 0 }' \
        "$REPO/crates/ecad-eval/splits.json"
}
# Jobs at once: --jobs if given, but never more than there are jobs left
# (boards × routers × passes, less the lines a --resume already has). The
# boards are --boards' entries (each names one board here: a whole id is
# that board alone, though a part of an id may match more), else --split's
# count, else the whole corpus; --extra adds its own.
jobs_wanted() {
    local boards routers passes work asked
    if [ -n "$(eval_arg boards '')" ]; then
        boards="$(count_list "$(eval_arg boards '')")"
    elif [ -n "$(eval_arg split '')" ] && [ "$(eval_arg split '')" != all ]; then
        boards="$(count_split "$(eval_arg split '')")"
    else
        boards="$(find "$ECAD_CORPUS/boards" -mindepth 2 -maxdepth 2 \
            -name unrouted.kicad_pcb 2>/dev/null | wc -l | tr -d ' ')"
    fi
    set -f
    for w in $ASKED_ARGS; do [ "$w" = --extra ] && boards=$(( boards + 1 )); done
    set +f
    routers=4
    [ -n "$(eval_arg routers '')" ] && routers="$(count_list "$(eval_arg routers '')")"
    passes="$(eval_arg repeat 1)"
    work=$(( boards * routers * passes ))
    [ "$RESUME" = 1 ] && work=$(( work - $(lines_done) ))
    [ "$work" -ge 1 ] || work=1
    asked="$(eval_arg jobs '')"
    if [ -n "$asked" ] && [ "$asked" -lt "$work" ]; then echo "$asked"; else echo "$work"; fi
}
# Each child is one thread (64 jobs held the load at 65 on 96 vCPUs), so
# a vCPU per job; c8g gives 2 GiB a vCPU against a child's 600 MiB at
# most. 16 at least, so the build stays a couple of minutes; 96 at most,
# the biggest under the 128-vCPU spot quota.
pick_type() {
    local n="$1" size vcpus
    for size in 4xlarge:16 8xlarge:32 12xlarge:48 16xlarge:64 24xlarge:96; do
        vcpus="${size#*:}"
        [ "$n" -le "$vcpus" ] && { echo "c8g.${size%%:*}"; return; }
    done
    echo c8g.24xlarge
}
JOBS_AT_ONCE="$(jobs_wanted)"
if [ "$TYPE_EXPLICIT" = 0 ]; then
    ITYPE="$(pick_type "$JOBS_AT_ONCE")"
    ITYPES="$ITYPE"
fi

# Every core unless asked otherwise: the box is rented for this alone, and
# ecad-eval's own default (half the cores) is for a laptop that is also
# used for other things. Its children are one thread each, bar the
# topological map's layer threads, which are brief. $(nproc) is the box's,
# worked out there.
JOBS_NOTE="as asked"
case " $EVAL_ARGS " in
    *" --jobs "*) ;;
    *) EVAL_ARGS="$EVAL_ARGS --jobs \$(nproc)"; JOBS_NOTE="every core" ;;
esac
EVAL_ARGS="${EVAL_ARGS# }"
# What step 5 runs, from ~/ecad.
RUNS="./target/release/ecad-eval run --name $NAME $EVAL_ARGS"
if [ -n "$SCRIPT" ]; then
    RUNS="NAME=$NAME RESUME=$RESUME bash ~/eval-script.sh"
    JOBS_NOTE="as $SCRIPT says"
fi
require_tracked scripts/aws/setup/eval.sh
build_tree_tarball

# ── 0. where to rent ──────────────────────────────────────────────────
say "Choosing a region"
if [ -n "$AMI" ] && [ "$(printf '%s' "$REGION_CANDIDATES" | wc -w)" -gt 1 ]; then
    REGION_CANDIDATES="${REGION_CANDIDATES%% *}"
    warn "--ami is region-specific; only $REGION_CANDIDATES will be tried"
fi
# Graviton families carry a g after the generation (c8g, m7g, c7gd).
case "${ITYPE%%.*}" in
    [a-z]*[0-9]g*) ARCH=arm64 ;;
    *)             ARCH=amd64 ;;
esac
AMI_SSM="/aws/service/canonical/ubuntu/server/$UBUNTU/stable/current/$ARCH/hvm/ebs-gp3/ami-id"
AMI_PINNED="$AMI"
PENDING_REGIONS="$REGION_CANDIDATES"
next_region || no_region_left
price_region

say "Plan"
printf '   %-12s %s\n' region "$REGION — $(region_name "$REGION")" type "$ITYPE ($ARCH)" \
    zones "$AZS" market "$(market_summary)" \
    eval "$RUNS" \
    jobs "$JOBS_NOTE$([ -z "$SCRIPT" ] && echo "; about $JOBS_AT_ONCE at once")$([ "$TYPE_EXPLICIT" = 0 ] && echo ', the type sized to them')" \
    corpus "$(printf '%s' "$CORPUS_COMMIT" | cut -c1-9)" \
    tree "$(printf '%s' "$TREE_COMMIT" | cut -c1-9)$([ "$TREE_DIRTY" = 1 ] && echo ' (dirty)')" \
    limit "${HOURS} h watchdog, deadman $(( DEADMAN / 60 )) h" \
    results "$LOCAL_EVAL/$NAME"
if [ "$SPOT" = 1 ]; then
    cheapest="$(region_min_spot "$REGION" "$AZS")"
    [ -n "$cheapest" ] && printf '   %-12s %s\n' cost \
        "at most about \$$(awk -v p="$cheapest" -v h="$HOURS" 'BEGIN{printf "%.2f", p*h}') ($HOURS h at \$$(fmt_price "$cheapest")/hr)"
fi

if [ "$ASSUME_YES" != 1 ]; then
    printf '\n   Launch? [y/N] '
    read -r reply
    case "$reply" in [yY]*) ;; *) die "aborted" ;; esac
fi

# ── 1–2. key, security group, launch ──────────────────────────────────
KEY_NAME_REQUESTED="$KEY_NAME"
KEY_FILE_REQUESTED="$KEY_FILE"
resolve_ssh_cidr
write_user_data "$DEADMAN"

LAUNCHED=0
TRIED=""
while :; do
    say "Launching $ITYPE in $REGION / $(region_name "$REGION")"
    TRIED="$TRIED $REGION"
    setup_keypair
    setup_security_group
    if launch_group_in_region; then LAUNCHED=1; break; fi
    warn "no $ITYPE available anywhere in $REGION ($(region_name "$REGION"))"
    release_region
    next_region || break
    price_region
    info "market: $(market_summary)"
done
[ "$LAUNCHED" = 1 ] || die "no $ITYPE capacity in any region tried:${TRIED}
   Nothing is running and nothing is billed."
INSTANCE_ID="${LAUNCHED_IDS[0]}"
info "$INSTANCE_ID in $AZ — $(region_name "$REGION")"

( sleep "$TIMEOUT"; kill -TERM $$ 2>/dev/null ) &
WATCHDOG=$!
disown "$WATCHDOG" 2>/dev/null || true

"${AWSC[@]}" ec2 wait instance-running --instance-ids "$INSTANCE_ID"
PUBLIC_IP="$("${AWSC[@]}" ec2 describe-instances --instance-ids "$INSTANCE_ID" \
    --query 'Reservations[0].Instances[0].PublicIpAddress')"
info "running at $PUBLIC_IP"

SSH_OPTS=()
while IFS= read -r o; do SSH_OPTS+=("$o"); done <<< "$(ssh_opts)"
rsh() { ssh "${SSH_OPTS[@]}" "ubuntu@$PUBLIC_IP" "$@"; }
say "Waiting for sshd"
wait_for_ssh "$ITYPE" "ubuntu@$PUBLIC_IP" "${SSH_OPTS[@]}"

# ── 3. upload ─────────────────────────────────────────────────────────
say "Uploading the working tree"
upload_tree "ubuntu@$PUBLIC_IP" "${SSH_OPTS[@]}"
if [ "$RESUME" = 1 ]; then
    UP=("$NAME")
    [ -z "$SCRIPT" ] || UP=($(cd "$LOCAL_EVAL" && ls -d "$NAME"*))
    tar -czf - -C "$LOCAL_EVAL" "${UP[@]}" \
        | rsh "mkdir -p ~/ecad/evals && tar -xzf - -C ~/ecad/evals"
    info "and the $(lines_done) lines pulled so far"
fi
# From here on the box has a tree, so a pull can mean something.
REMOTE="ubuntu@$PUBLIC_IP"

# ── 4. setup ──────────────────────────────────────────────────────────
say "Setting up (packages, rust, corpus, build)"
# Under nohup and asked after, as the run is: a dropped ssh once ended the
# setup and cost the box. setup.rc appears when it ends.
SETUP="rm -f ~/setup.rc; nohup bash -c \
    'bash ~/ecad/scripts/aws/setup/eval.sh $CORPUS_COMMIT; echo \$? > ~/setup.rc' \
    > ~/setup.log 2>&1 < /dev/null &"
rsh "$SETUP" || { sleep 10; rsh "$SETUP"; } || die "could not start the setup"
SETUP_RC=""
SETUP_BY=$(( $(date +%s) + 1200 ))
while [ -z "$SETUP_RC" ] && [ "$(date +%s)" -lt "$SETUP_BY" ]; do
    sleep "${SETUP_POLL:-10}"
    SETUP_RC="$(rsh 'cat ~/setup.rc 2>/dev/null' 2>/dev/null | tr -d '\r')" || true
done
for i in 1 2 3; do
    rsh 'cat ~/setup.log' > "$WORK/setup.log" 2>/dev/null && break
    sleep "${SETUP_POLL:-10}"
done
cat "$WORK/setup.log"
[ "$SETUP_RC" = 0 ] || die "setup $([ -n "$SETUP_RC" ] && echo failed || echo 'did not end in 20 minutes') (log above)"

# ── 5. start ──────────────────────────────────────────────────────────
say "Starting $RUNS"
[ -z "$SCRIPT" ] || rsh 'cat > ~/eval-script.sh' < "$SCRIPT"
# Under nohup, its stdin /dev/null, so a dropped ssh doesn't stop it; its
# children exit when it does (E1b). eval.rc appears when it ends. The cd
# is its own command, not `cd && nohup … &`: that backgrounds the whole
# list as a subshell that keeps ssh's output open, and ssh never returns.
rsh "rm -f ~/eval.rc; cd ~/ecad || exit 1; nohup env \
    ECAD_CORPUS=\$HOME/pcb-corpus ECAD_EVAL_COMMIT='$TREE_COMMIT' \
    ECAD_EVAL_DIRTY='$TREE_DIRTY' ECAD_EVAL_MACHINE='$ITYPE' \
    bash -c '$RUNS; echo \$? > ~/eval.rc' \
    > ~/eval.log 2>&1 < /dev/null &"

# ── 6. watch and pull ─────────────────────────────────────────────────
say "Running — pulling every ${PULL_EVERY}s into $LOCAL_EVAL/$NAME"
FAILS=0
while :; do
    # Short sleeps, so the end of a run is seen within a minute.
    waited=0
    while [ "$waited" -lt "$PULL_EVERY" ]; do
        sleep 30; waited=$(( waited + 30 ))
        rsh 'test -f ~/eval.rc' 2>/dev/null && break
    done
    if pull_results; then
        FAILS=0
        info "$(date +%H:%M) $(lines_done) lines, load $(rsh 'cut -d" " -f1-3 /proc/loadavg' 2>/dev/null || echo '?')"
    else
        FAILS=$(( FAILS + 1 ))
        state="$("${AWSC[@]}" ec2 describe-instances --instance-ids "$INSTANCE_ID" \
            --query 'Reservations[0].Instances[0].State.Name' 2>/dev/null || echo unknown)"
        case "$state" in
            shutting-down|terminated|stopping|stopped)
                reason="$("${AWSC[@]}" ec2 describe-instances --instance-ids "$INSTANCE_ID" \
                    --query 'Reservations[0].Instances[0].StateReason.Message' 2>/dev/null || true)"
                REMOTE=""
                die "the instance is $state ($reason). $(lines_done) lines were pulled; carry on with:
      $0 --name $NAME --resume $([ -n "$SCRIPT" ] && echo "--script $SCRIPT" || echo "--eval-args '$ASKED_ARGS'") --hours $HOURS$([ "$TYPE_EXPLICIT" = 1 ] && echo " --type $ITYPE")" ;;
        esac
        warn "pull failed ($FAILS in a row; instance $state)"
        [ "$FAILS" -ge 6 ] && die "no contact with the instance for six pulls"
    fi
    if rsh 'test -f ~/eval.rc' 2>/dev/null; then
        RC="$(rsh 'cat ~/eval.rc' 2>/dev/null | tr -d '\r')"
        break
    fi
done

say "ecad-eval exited ${RC:-?}"
rsh 'tail -5 ~/eval.log' 2>/dev/null | sed 's/^/   /' || true
[ "${RC:-1}" = 0 ] || die "ecad-eval failed (its log: $LOCAL_EVAL/$NAME/ec2-eval.log)"
# cleanup() pulls once more and terminates on the way out.
