# 01: Define In-Scope Core cutoff and Verified Group criteria

Type: grilling
Status: resolved
Blocked by: None

## Question

In `docs/CLIENT.md`, there are 56 **Registry Groups** (8 **Verified Groups**, 47 **Partial Groups**, 1 open — Group 51, already in `Out of scope`).

1. Which exact groups belong to **In-Scope Core** (and are any other groups besides Group 51 excluded or split so the denominator for ≥ 90% is unambiguous)?
2. What is the concrete bar to promote a **Partial Group** to a **Verified Group** across three categories:
   - deterministic protocol/physics/demo logic (automated test bar),
   - live networking / 0.7 / public servers (local server vs public server bar),
   - rendering / UI / audio / input (GUI script vs visual diff vs manual playtest bar)?
3. In what order should the remaining **In-Scope Core** groups be grouped into `/to-spec` delivery waves?

## Answer

**Scope.** Confirmed on 2026-12-26. Count each group once, including groups 1 through 50 and 52 through 56. Only group 51 is excluded. Keep gameplay editing in 49 and RU/EN in 44. The exclusions in the map apply to individual scenarios within mixed groups. The threshold is 50 of 55. The registry currently lists eight verified scenarios, leaving 42 more groups if all eight meet the criteria below.

**Evidence.** Require end-to-end coverage of the agreed scenarios and no open blockers. Record the command or reproducible steps, reference, expected and observed results in docs/PORT-LOG.md before promotion.

- Protocol, physics and demos require automated comparison with the original.
- Networking requires integration tests with real local servers. Use public servers for scenarios specific to that environment.
- Graphics, sound and input require GUI tests and reproducible visual or manual checks.

**Delivery order.**

1. Networking, 0.7, Dummy and reconnection.
2. Physics, AntiPing and prediction.
3. Console, settings and menus.
4. Graphics, effects, sound and input.
5. Server browser, HUD, chat and voting.
6. Demos, ghosts, export and editor.
7. Audit evidence and count verified groups against the 50/55 threshold.
