---
name: kirizen-development
description: Coordinate Kirizen milestones with one execution owner.
---

# Kirizen engineering workflow

1. Inspect the checkout, instructions, prior evidence and scope. Record the dependency graph and exclusive file owners. Reserve manifests, lockfiles, shared contracts and final reconciliation for the lead unless explicitly assigned.
2. Agree on interfaces before handing off dependent work. Use real specialists for independent implementation and static review. Fill useful slots dynamically up to 20 within runtime, memory and context limits. Schedule waves as dependencies clear. Prefer disjoint files in one checkout. Avoid duplicate caches, targets and worktrees.
3. **Only the main agent executes any verification.** Delegates may inspect source, docs and existing evidence, write assigned code, fixtures or scripts and review supplied diagnostics. Never invoke builds, launchers, installs, formatting, tests, GUI automation, verification scripts, benchmarks, profilers or packaging, even indirectly or via another agent.
4. Send the lead an **execution-unverified** handoff with files, assumptions, requested command, required preconditions, expected observation and risks. Continue independent work. The lead batches compatible requests, serializes compilation through [BuildMgr](AGENTS.md#local-windows-resources), runs native checks and measurements separately and returns real diagnostics to the writer. Record evidence and any violations. A written test is pending until run.
5. The lead reviews, integrates and corrects ordinary issues without approval pauses. Run one final integrated gate covering format, locked build, lint, applicable tests, native behavior, performance, documentation, licenses and independent review. Recheck affected paths after fixes. Report blocked and skipped coverage.
6. Automate ordinary functional verification using temporary profiles, synthetic fixtures, controlled input and independent readers. Record implementation, automated, native, decoded and static evidence separately from unverified, blocked and unsupported cases. Reconcile skipped checks against the integrated tree. Investigate test harnesses before referring a hardware or permission gap to the owner. Never assign routine QA to the owner.
7. Stop only for consequential ambiguity, weaker requirements, consent for destructive or persistent changes, an unavoidable critical blocker or completion. Preserve unrelated work. Use focused Conventional Commits, one consolidated milestone report and one sanitized cumulative archive checked against committed content. No push without approval.
