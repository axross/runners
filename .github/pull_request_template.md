<!--
Thanks for the pull request! Fill in every section below, and delete a
section that does not apply rather than leaving it empty. Detailed guidance:
.claude/skills/software-development/references/pull-request-descriptions.md

Title: use a Conventional Commits header — `<type>[scope][!]: <description>`
(e.g. `fix(parser): handle empty input`), per
.claude/skills/conventional-commits/SKILL.md.

Keep the pull request small and single-purpose; split unrelated changes into
separate pull requests. A change expected to be too large for one pull request
is planned as several, under the pull request size guideline in
.claude/skills/software-development/references/pull-request-size.md. Name any
size exception the pull request relies on, or the owner's decision to deliver
an oversized change as one pull request, who decided and why, in the Summary.
-->

## Summary

<!--
What this change does and, above all, WHY. The diff already shows what
changed — explain the problem or motivation, why this approach was chosen,
and any known trade-offs or shortcomings. Write it self-contained: linked
pages rot or sit behind access walls, so summarize their key points inline.
-->

## Related issues

<!--
Link the tracking issue with a closing keyword so merging closes it. Put
closing keywords only here in the body, never in commit messages. A part of a
split change, other than its last, writes "Part of #" instead, per
docs/agent-work/change-delivery.md#a-change-delivered-in-several-pull-requests.
If there is no related issue, say so here instead of deleting the section.
-->

Closes #

## Acceptance criteria

<!--
copy diff-verifiable and designated out-of-tree criteria verbatim with status,
evidence links, plan revision, and omitted-criterion accounting, per
docs/agent-work/acceptance-evidence.md. Keep this section; the reviewer uses
it without opening the tracking issue.
-->

## Verification

<!--
Evidence, not assertion. Where CI does not cover the changed paths, give a
one-line local-check summary: the command, its result and the tested commit.
Add the manual checks performed. Name each skipped required check under the
risks section below, with the risk it leaves. Do not repeat the results of
checks CI reports for the same commit, and do not paste transcripts. Claim that
CI excludes a path only where the CI configuration or a run establishes it, and
state a pending or failed status as it is. When the linked issue lists acceptance criteria, state each
criterion's status.
Required pre-ready evidence is not satisfied by reviewer silence or a pending
post-merge check. Identify approved post-merge follow-ups separately, with their
tracking and evidence destinations. For user-visible changes, add before/after
screenshots or a recording.
-->

## Risks and breaking changes

<!--
Breaking changes (what breaks, who is affected, the migration path), risky
areas to scrutinize, and rollback notes. Name each skipped required check, why
it was skipped, and the risk it leaves. Delete this section if there are none.
-->

## Notes for reviewers

<!--
Help the review start well: where to begin reading, what kind of feedback
you want, contentious decisions, and open questions. Delete this section if
there is nothing to flag.
-->
