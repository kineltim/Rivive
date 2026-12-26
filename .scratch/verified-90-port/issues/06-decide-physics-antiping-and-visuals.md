# 06: Decide AntiPing, DDNet physics, and visual parity bar

Type: grilling
Status: resolved
Blocked by: 01, 03

## Question

Using findings from [03: Research AntiPing prediction horizon, teleport/turret ambiguity, and CFlow](./03-research-antiping-and-cflow.md) and [01: Define In-Scope Core cutoff and Verified Group criteria](./01-in-scope-registry-cutoff.md):

1. Should Rivive expand the 25-tick AntiPing prediction horizon or match DDNet's dynamic cap, and what tolerance for position corrections under jitter counts as **Verified Group**?
2. Is `CFlow` in scope or `Out of scope`? Which particle/trail/PvP-rotation fidelity gaps must be closed before marking Groups 20–27 and 41 as **Verified Groups**?
3. Which verification harness (demo frame comparison vs proxy-jitter test vs GPU benchmark) becomes the canonical gate?

## Comments

**Reference check, 2026-12-26.** DDNet `81a2cb137` uses a strict bound in `OnPredict`: the lead must be less than `50 + floor(margin_ms / 20)` ticks. At 50 Hz the largest allowed lead is 49 to 64 ticks. Without `SyncWeaponInput` the margin is 10 ms. `cl_antiping_limit` is measured in milliseconds. Check both player clocks and the reset conditions.

**Corrections to 03.** DDNet picks the first exit for ambiguous hook teleports. Rivive waits. Both wait for new turret shots. The damage star sizes already agree to rounding. Compare grenade rotation, particle layers, smoke velocity and late trail reconstruction. Demo playback disables prediction in DDNet, so test reconstructed trails separately during live play.

**Proposed measurement.** Compare consecutive predictions for the same tick in world units on matched jitter traces. Keep the 95th percentile and late inputs per 100 separate. The proposed tolerances are acceptance criteria under discussion, not measured results.

## Answer

**Confirmed on 2026-12-26.** Match the dynamic DDNet limit, predict the first hook exit and exclude inactive CFlow. Check particle ordering, trails and grenade rotation separately from physics. Use UDP jitter for motion and matched demo frames for rendering. Accept a p95 correction up to two world units above DDNet under matched conditions. The paired test also enforces an absolute p95 of two units against server positions. The two measurements have different baselines. Direct client-to-client correction traces and visual checks with late projectiles remain open.
