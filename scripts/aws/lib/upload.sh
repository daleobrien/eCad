# upload.sh — getting this working tree onto an instance.
#
# Tracked files as they are on disk, not HEAD — so a local edit is what
# gets measured. Unpacked over ~/ecad, not into a fresh one, so a re-run
# on the same box keeps its target/ (the build and the eval's results).
#
# Requires: common.sh. Caller sets WORK and has cd'd to the repo root.

[ -n "${ECAD_AWS_UPLOAD_SH:-}" ] && return 0
ECAD_AWS_UPLOAD_SH=1

# The tarball is `git ls-files`, so an UNTRACKED file does not travel — and
# a script this run is about to execute on the instance is exactly the kind
# of file that is new and not added yet. That failure surfaces as "No such
# file or directory" after the instances are booted and provisioning has
# started, which is several minutes of two machines' billing to learn
# something `git status` knew before anything launched. So the caller names
# what it is going to run, and this is checked while the bill is still zero.
require_tracked() {  # require_tracked <repo-relative path>...
    local path missing=""
    for path in "$@"; do
        git ls-files --error-unmatch "$path" >/dev/null 2>&1 || missing="$missing $path"
    done
    [ -z "$missing" ] && return 0
    die "these are not tracked by git, so they will not reach the instance:
      $(printf '%s' "$missing" | tr ' ' '\n' | sed '/^$/d' | sed 's/^/  /' | tr '\n' ' ')
   The working tree is uploaded as \`git ls-files\` output — tracked files as
   they are on disk, so a local EDIT travels but a new file does not. Add
   them and re-run; nothing has been launched and nothing is billed:
      git add$missing"
}

# Built once per run even when several instances receive it.
TREE_TARBALL=""
build_tree_tarball() {
    [ -n "$TREE_TARBALL" ] && return 0
    # macOS bsdtar stores xattrs (com.apple.provenance and friends) as
    # LIBARCHIVE.* pax headers, and GNU tar on the instance then warns
    # about every one of them. Drop them at the source. The flags are
    # probed rather than assumed so this still works when driven from a
    # Linux box.
    local tar_c=(tar) opt
    for opt in --no-xattrs --no-mac-metadata --no-fflags; do
        tar "$opt" --help >/dev/null 2>&1 && tar_c+=("$opt")
    done
    git ls-files -z | COPYFILE_DISABLE=1 "${tar_c[@]}" --null -T - -czf "$WORK/ecad.tar.gz"
    TREE_TARBALL="$WORK/ecad.tar.gz"
    info "$(du -h "$TREE_TARBALL" | cut -f1) of tracked files"

    # ── provenance ────────────────────────────────────────────────────
    # The tarball has no .git, so ecad-eval on the box cannot ask git what
    # it is running. Stamp the commit and whether the tree is dirty here,
    # where .git exists; eval_ec2.sh passes them on as ECAD_EVAL_COMMIT
    # and ECAD_EVAL_DIRTY, which run.json records.
    TREE_COMMIT="$(git rev-parse HEAD 2>/dev/null || echo unknown)"
    TREE_DIRTY=0
    [ -n "$(git status --porcelain --untracked-files=no 2>/dev/null)" ] && TREE_DIRTY=1
    info "stamped $(printf '%s' "$TREE_COMMIT" | cut -c1-9)$([ "$TREE_DIRTY" = 1 ] && echo ' (dirty)')"
}

# upload_tree <ssh-target> <ssh-opt>...
upload_tree() {
    local target="$1"; shift
    build_tree_tarball
    scp "$@" -q "$TREE_TARBALL" "$target:/tmp/ecad.tar.gz"
    ssh "$@" "$target" \
        'mkdir -p ~/ecad && tar -xzf /tmp/ecad.tar.gz -C ~/ecad && rm -f /tmp/ecad.tar.gz && chmod +x ~/ecad/scripts/aws/*.sh ~/ecad/scripts/aws/setup/*.sh 2>/dev/null; true'
}
