---
name: ecad-finish-step
description: Finish a change in eCad - format, make check, keep the docs in step (user guide, CLAUDE.md folder map, progress log) and commit the house way. Use after making any code change in this repo, before telling the user it's done, and when the user says to commit.
---

# Finish a step in eCad

## 1. While iterating: targeted tests only

Run just what the change touches; save the full check for the end.

```bash
PATH="/opt/homebrew/opt/rustup/bin:$PATH" cargo test -p ecad-core --test <name>   # tests/<name>.rs
PATH="/opt/homebrew/opt/rustup/bin:$PATH" cargo test -p ecad-core --lib <module>  # a module's unit tests
PATH="/opt/homebrew/opt/rustup/bin:$PATH" cargo build -p ecad-app                 # the app compiles
```

## 2. Docs to keep in step

Check each; most changes touch two or three.

| Doc | Update when |
| --- | --- |
| `docs/using.md` | anything the user sees or does changes (a card, a button, a mark on the sheet) |
| `CLAUDE.md` folder map | a file is added, or a file's role grows (a new public piece worth finding) |
| `docs/rust-port-plan.md` | **always**: one progress-log entry at the end, `### <date> — <short title>`, a bullet saying what changed, the key names (`module::fn`), "No saved field." when true, and the tests |
| `docs/file-formats.md` | a saved struct changes. Avoid it: a new saved field needs a revision bump, a fixture in `crates/ecad-core/tests/fixtures` and a test in `tests/format.rs`. Prefer a value worked out from what's saved. |

Write the docs in the project's plain style: short sentences, what the user sees.

## 3. The full check

```bash
PATH="/opt/homebrew/opt/rustup/bin:$PATH" cargo fmt
PATH="/opt/homebrew/opt/rustup/bin:$PATH" make check > <scratchpad>/check.log 2>&1; echo exit $?
```

It must exit 0 with no warnings (`make check` is fmt check, `clippy -D warnings`,
all tests). On failure, read the log around `error`/`warning` lines. Common
clippy catches: `type_complexity` (let the type be inferred or add a `type`
alias), unused imports after a UI change, a local shadowing a function name.

When searching the log, quote patterns or add a regex metacharacter (e.g.
`'^(error|warning)\b'`); a bare word that matches a symbol name is blocked by
the Gortex hook, and the whole command with it.

## 4. Report

Say what changed, that `make check` passed, and what was **not** checked
(usually: not seen in the running app). Never claim a UI change looks right
without seeing it.

## 5. Commit (only when the user asks)

- Stage files **by name**; never `git add -A` or `git add .`. Check
  `git status --short` first: every changed file should be this change's.
- Message: a short subject, a blank line, then a few lines on **why**, then the
  trailer:

```bash
git commit -q -F - <<'EOF'
Subject in a few words

Why the change was needed, in one or two sentences.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
EOF
git log --oneline -1 && git status --short
```

- Never push. Never amend unless asked.
- Tell the user the commit hash, that the tree is clean, and that nothing was
  pushed.
