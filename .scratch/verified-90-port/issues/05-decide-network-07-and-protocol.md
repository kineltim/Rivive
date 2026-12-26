# 05: Decide network, 0.7 settings/votes, and protocol extension scope

Type: grilling
Status: resolved
Blocked by: 01, 02

## Question

Using findings from [02: Research DDNet checksum protocol and 0.7 Sv_ServerSettings/Sv_GameMsg gaps](./02-research-protocol-checksum-and-07.md) and the verification bar from [01: Define In-Scope Core cutoff and Verified Group criteria](./01-in-scope-registry-cutoff.md):

1. Do we implement `NETMSG_CHECKSUM_REQUEST`/`RESPONSE`/`ERROR` in **In-Scope Core**, or mark checksum & `MyOwn*` examples as `Out of scope`?
2. What exact 0.7 `Sv_ServerSettings` / `Sv_GameMsg` behaviors (including **Dummy** sync and UI button enable/disable states) must land in the next networking `/to-spec`?
3. How do we close `NETMSG_REDIRECT` verification (real redirecting server vs local test harness reproducing server-initiated redirect for main + **Dummy**)?

## Comments

**2026-12-26, Rivive 0.10.51.** `cargo test --locked --no-default-features --lib checksum` passed all three tests for digest inputs, errors, reliable replies and demo playback. `python3 tests/protocol_inventory.py --check` passed. These checks cover Rivive's executable-based implementation. They do not establish interoperability with a server expecting the DDNet C++ memory layout.

**Network checks.**

- Preserve the RCON exceptions for `spec_vote` and `kick_min`. Check voting and team controls with both `cl_dummy` values against DDNet 20.4. Avoid adding restrictions based solely on `team_balance` or blocking the spectator button under `team_lock`.
- Compare valid 0.7 `Sv_KillMsg` packets with a negative killer against the reference translation to the victim ID. Check invalid IDs and race kill suppression separately.
- Show `TEAM_BALANCE_VICTIM` and `SPEC_INVALIDID` from either connection in the HUD. Verify both active players and a single copy of shared announcements.
- Run `vanilla_team_balance_with_dummy` in `tests/vanilla7.rs` on Teeworlds 0.7.5. Verify race finish chat and kill suppression on a race server. Record results separately from HUD checks.
- Use the two-server [redirect matrix](../../../docs/PORT-LOG.md#перенаправление-пары-с-dummy-и-ci-в-01050) for local acceptance. Keep public redirect in issue 08 as an additional check.

## Answer

**Confirmed on 2026-12-26.** Retain executable-based checksum replies and document the C++ layout limitation. Keep `MyOwn*` UUIDs registered and exclude upstream examples from mandatory behavior. Accept the local redirect matrix. Follow the network checks above for 0.7. The local Teeworlds 0.7.5 balance test passed. Public race and redirect checks remain in [08](08-manual-verification-checklist.md).
