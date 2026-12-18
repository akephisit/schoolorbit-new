---
name: schoolorbit-development
description: Automatically use for ordinary SchoolOrbit implementation, bug fixes, refactoring, tests, code reviews, contracts, database, pipeline, development-rule or skill changes; explicit invocation is optional. The primary agent analyzes, implements, verifies and delivers the work itself, delegates only bounded optional work, and obtains independent read-only review for high-risk changes. Scale effort and checks to impact. Do not turn general questions into implementation or use for unrelated chat.
---

# SchoolOrbit development workflow

Read the repository-root [`.rules`](../../../.rules) first. It is the sole development standard.
Use the [documentation index](../../../docs/README.md) to select relevant references.
Read `.rules` from the assigned checkout after every resume or base update.
This skill routes work; domain conventions and agent policy stay in `.rules`.
Apply `.rules` → `Automatic workflow activation` for ordinary project work requests without a
special command. A delegated agent keeps its assigned role; loading this file does not make it
start its own delegation. Explanation-only requests do not start implementation or PR delivery.

## Start

1. Establish the user's requested outcome and current authorization, inspect the actual
   implementation, and refresh GitHub as required by `.rules`. Preserve work owned by other sessions.
2. State a short plan, impacted owners, dependencies and applicable verification before editing.
   Apply `.rules` → `Applicability and conflicting examples` and record the working agreement
   from `Consistency decisions and final review`; retain it through implementation and resume.
   Use the approved specification/plan process for large, high-risk (judged by consequence) or
   architectural work under `.rules`.
3. Classify the change under `.rules` → `Agent roles and coordination`: routine or high-risk, and
   the recommended reasoning effort. For high-risk or high/xhigh-category work, when the
   recommended model or effort exceeds the session's known setting, recommend the switch and wait
   for the user's choice before those edits; independent work continues meanwhile. The user's
   choice stands for the task unless the work escalates. When the setting is unknown, state the
   recommendation once before xhigh-category edits and then proceed. The skill cannot change the
   session's model or effort; otherwise work continues without a pause.

## Implement

1. The primary agent implements the change itself, including text, documentation, workflow,
   tests and repairs. Fix root causes at their authoritative owner; run focused checks while working.
2. Delegate only when it clearly helps, under `.rules` → `Optional delegation`: a read-only
   Explorer for broad searches, parallel writers for independent outcomes with an agreed interface
   and disjoint files, or a Data/Migration or Pipeline specialist before the decision it informs.
   Use the host's actual spawn tools; a new chat/thread does not replace a subagent.
3. Give every child this bounded assignment and inspect its report before dependent work proceeds:

```text
Role and outcome:
Requested model/reasoning effort:
Current user decisions and constraints:
Base commit and tree; shared checkout or isolated worktree with its reason:
Allowed paths and read-only or writer status:
Protected/shared files (owned by the primary agent unless stated):
Dependencies and agreed interface:
Applicable .rules sections and canonical references to read:
Focused verification:
Completion criteria and blocking conditions:
Deliverable: changed paths or findings with file/line evidence, actual checks and results,
problems, known causes and remaining uncertainty.
Do not stage/commit/push (except commits on an assigned isolated worktree branch), switch
branches, stash/reset/clean, revert others' work or start agents. Never open/update PRs, merge,
run workflows or trigger production operations. Acknowledge a checkpoint pause and resume only
after the primary agent confirms the new HEAD. Your report is a handoff, not completion of the
user's task.
```

4. In a shared checkout, keep shared files, generators, migration numbering, Git mutations and
   the single Cargo build owner with the primary agent under `.rules`. If one checkout is
   requested for several features, serialize feature-writing phases.

## Open a draft and save checkpoints

1. Follow `.rules` → `Git branches, worktrees, and integration`: after the first meaningful commit,
   push and open/attach a draft PR within the user's delivery scope. Reuse that PR for the feature.
   Honor local-only, no-push and host restrictions on pull requests.
2. At a useful milestone, pause any delegated writers, inspect and stage only the agreed
   checkpoint paths, review the staged diff, run `git diff --cached --check`, then commit/push.
   Record the checkpoint and actual check status; do not describe an untested checkpoint as verified.
3. Keep the PR draft while work, required independent review or required checks are incomplete.

## Verify and review

1. Before final acceptance, fetch `origin` and check
   `git merge-base --is-ancestor origin/main HEAD`; freshness of local `main` alone is insufficient.
   If behind/diverged, follow `.rules` → `Git branches, worktrees, and integration`: require a clean
   tree, merge latest main, resolve semantic conflict edits at their owners, repeat affected checks
   and review, push and re-establish the latest-main `Pipeline gate`. Never blindly use GitHub
   update-branch or bypass protection.
2. Select checks under `.rules` section 11 and run the owning runners or focused recipes in
   [testing](../../../docs/TESTING.md). Report exact commands, tested tree/environment, failures,
   cancelled checks and unrun required checks.
3. Review every changed file against the working agreement and `.rules`. For test changes follow
   `.rules` → `Test integrity and legitimate corrections`: record the old/new requirement and
   evidence; independent review, when required, assesses the change and verification checks actual
   outcomes and regression detection.
4. A high-risk change requires independent read-only review before the PR becomes ready (without a
   PR, before reporting completion). Freeze the complete candidate and start a fresh read-only
   reviewer subagent, without inherited or forked conversation context, that did not write it,
   using the most capable offered model; a separate session or a human reviewer also qualifies.
   Give it the requirement, the recorded working agreement, base and candidate commit/tree IDs,
   applicable `.rules` sections and checks already run, not your conclusions. Keep the candidate
   unchanged until the review finishes; the reviewer covers the scope in `.rules`, including test
   and coverage adequacy. Self-review and advisor guidance are not independent review. If no
   independent reviewer is available, report that concrete blocker and keep the PR in draft; mark
   it ready only after the user explicitly accepts the missing review. Other authorized work
   continues.
5. Repair failures and blocking findings yourself under `.rules` → `Reports, failure recovery and
   completion`, rerun affected checks and, for high-risk changes, affected review. A blocking
   finding closes only by a re-checked correction or the user's explicit decision; record any
   rejected finding and its rationale in the PR. Investigate pre-existing failures rather than
   treating them as an automatic stopping condition.

## Deliver and resume

Only the primary agent performs the PR/integration and production workflow defined in `.rules`.
Follow [operations](../../../docs/OPERATIONS.md) for selected production changes and acceptance.
For ordinary implementation delivery, follow `.rules` → `Reports, failure recovery and completion`
through eligible integration without asking again for already-authorized actions, unless the user
or host restricts delivery. The first-controller merge-strategy transition in `.rules` is not a
recurring approval checkpoint. Track CI, automatic integration and selected deployment/required
acceptance to a verified terminal result.

At a handoff or compaction, retain a short task-state checkpoint in chat/tool state: requested
outcome, current user decisions, base/candidate tree, delegated ownership, completed evidence,
unresolved findings and the next dependent action. Re-read actual repository state when resuming.
Do not create another Markdown status report or treat old evidence as current.

End with the summary required by `.rules` → `Reports, failure recovery and completion`: outcome,
actual model/reasoning settings and subagents used, whether independent review ran, problems with
known causes and resolutions, actual check results, PR/merge and deployment/acceptance status, and
remaining work or limitations. A blocked handoff identifies the missing input and does not claim
completion. Keep the summary in chat/PR, not a new tracked report.
