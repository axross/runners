---
type: Procedure
title: Run an Amp review round
description: Start a fresh child thread, verify its review and end the thread under the host conditions.
---

# Run an Amp review round

## Amp review child thread from Amp

Select the provider under [the post-push review gate](./independent-review.md#the-post-push-review). Before creating the thread, check [the scope of the standing grant](./delivery-grant.md#authorizing-delivery-operations) and the session's [archive confirmation or recorded refusal](./host-permissions.md#confirming-review-thread-cleanup-at-the-plan-gate-in-amp).

The Amp route follows
[Loop Engineering's review workflow](../../.claude/skills/loop-engineering/references/review-workflow.md)
with this project's choices. Each round runs in a new Amp thread that the run
starts and owns.

1. Start the child with the neutral assignment that the
   [Routes That Create a Review Child](../../.claude/skills/loop-engineering/references/review-workflow.md#routes-that-create-a-review-child)
   section of Loop Engineering's review workflow describes. Beyond what that
   workflow excludes, carry none of the author's claimed verdicts. Tell the
   child to read the actual change and surrounding code, not to edit, push,
   or delegate, to post its review itself, and to report the review's URL, the
   reviewed commit, which of those limits its host enforced, and any
   limitations.
2. Right after the child starts, checkpoint its thread URL and round in run
   state, through [Save and resume run state](./run-state.md#save-and-resume-run-state).
3. The child posts its review on the pull request in the form REVIEW.md's Amp
   arrangement sets.
4. Wait for the child with Amp's thread-wait tool, a delegated-worker
   completion under [Waiting and Watching](./independent-review.md#waiting-and-watching), within
   [Loop Engineering's waiting bound](../../.claude/skills/loop-engineering/references/post-push-review.md#waiting-bound).
   Then read the posted review back, confirm that it is submitted rather than
   pending, and correlate it with the round's child thread and the reviewed
   commit. Record the child's report of which limits its host enforced in run
   state. [Review coverage evidence](./independent-review.md#review-coverage-evidence) applies to the result.
5. Archive the child thread once its result is verified, preserving its
   history, and confirm the archive, under the plan-gate archive confirmation
   Agent Sessions describes. Record the review's URL and the archive status in
   run state.

A child that cannot post, a review that does not appear, and a review that does
not correlate are failures of the selected route, which block the review gate as
[The Post-Push Review](./independent-review.md#the-post-push-review) states. Record the incomplete evidence, then,
once the child has settled or been stopped, archive that round's child too when
the plan-gate archive confirmation allows it.

When the maintainer declined the plan-gate archive confirmation, the archive fails, or a
failed round's child is still working when the run stops, give the maintainer
the thread's URL, the reason it remains, and the steps: open it on ampcode.com
and choose **Archive** in its More Actions menu, or run `amp threads archive`
with its thread ID. Loop Engineering's
[Review Session and Thread Cleanup](../../.claude/skills/loop-engineering/references/review-workflow.md#review-session-and-thread-cleanup)
states what the handoff for a thread left unarchived carries, that the change may
finish with the failed cleanup reported once that handoff and every other gate are
complete, and what to check on the pull request and the child's state after a
lost response or interruption.
