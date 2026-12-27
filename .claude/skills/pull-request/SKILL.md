---
name: pull-request
description: Review the current changes, fix every finding, then commit, push and open a pull request.
disable-model-invocation: true
---

# Pull request

Take the current changes from the working tree to an open pull request. Running
this command is the user's approval to commit, push and open the pull request,
so do not ask again. Do the steps in order. If one fails and you cannot fix it,
stop and say which steps are done and which are not.

Extra instructions from the user, if any: $ARGUMENTS

## 1. Check the starting point

- Run `git status` and `git fetch`, and look at the full diff, including
  untracked files and any commits that are not on `origin/main`.
- If there is nothing to put in a pull request, say so and stop.
- Run `gh auth status`. If `gh` is missing or logged out, tell the user now, then
  carry on. Steps 2 to 4 may still work.
- If the current branch is `main`, or its pull request is already merged, create
  a new branch with a short descriptive name. Base it on `origin/main` and bring
  the uncommitted changes along. Never commit to `main`.

## 2. Review and fix

- Run the `code-review` skill on everything that will be in the pull request,
  including untracked files.
- Fix every finding. If a finding is wrong, or fixing it needs a decision from the
  user, leave it and give the reason in the final summary.
- Run these checks and fix any failures:
  - `cargo fmt --all`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
- If the fixes were substantial, review them once more.

Do not go on while a check is failing.

## 3. Commit

- Stage all staged, unstaged and untracked changes with `git add -A`.
- Check the staged file list. Leave out secrets and generated files, and mention
  them in the summary.
- Commit with a short message in the imperative that describes the change.
- If Git has no author identity, stop and ask the user to set one.

## 4. Push

- Run `git push -u origin HEAD`. Never force-push.

## 5. Open the pull request

- If the branch already has an open pull request, update its description if needed
  instead of opening another.
- Otherwise run `gh pr create --base main` with a clear title and a description
  covering what changed, why, and how it was tested.
- Do not merge it.

## Finish

Give the user the pull request link, the findings that were fixed, and any that
were not, with the reasons.
