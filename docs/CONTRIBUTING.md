# Contributing to Kirizen

Start with the [requirements](REQUIREMENTS.md) and [phase gates](ROADMAP.md). Keep the experimental Linux port distinct from [Windows candidate hardening](research/PHASE_8_1_REPORT.md). Follow the [synthetic fixture procedure](research/phase_8_1/REPRODUCE.md). Preserve the experimental controls. Never replace a personal clipboard during testing. Leave persistent integration off during verification. Apply the [central execution policy](../SKILL.md) and stop before public distribution or comprehensive Linux qualification.

## Change workflow

1. Inspect the working tree and protect unrelated changes. Identify the requirement, risk and smallest change that addresses it. Coordinate shared files before editing.
2. For a defect, describe expected and observed behavior, versions and reproduction steps. Prefer a failing regression test first. Use a synthetic image or desktop. Never submit real screenshots, raw traces, personal paths, credentials or dumps.
3. Explain platform constraints, including which behavior depends on a compositor or desktop service. For research, link the primary source near the claim. Give API or library version, compatibility limits and what remains untested. Distinguish observation, hypothesis and recommendation. Record significant choices through the [ADR process](adr/README.md).
4. Follow [local build policy](../AGENTS.md). For future code, justify dependencies and features, review redistribution terms and document native safety contracts. Keep source and docs in English. Update English and Russian UI strings together.
5. Apply [relevant tests](TESTING.md). Include a comparable [performance report](PERFORMANCE.md) for affected paths and [security checks](SECURITY.md) for changes to data handling. Explain anything untested. For documentation check links, status labels and consistency with the canonical source.
6. Review the staged diff and whitespace, then make focused English Conventional Commits such as `docs(research): clarify capture timing` or `fix(capture): reject stale output geometry`. Describe scope, evidence, limitations and follow-up decisions in the review request.

Keep the Kirizen source under [MIT](../LICENSE). Preserve third-party obligations. Flag unclear terms before copying or distributing anything. For suspected vulnerabilities, avoid public disclosure of sensitive details. A private reporting channel has yet to be designated.
