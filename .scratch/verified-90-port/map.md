# Wayfinder Map: Verified 90% Linux/Vulkan Port

## Destination

Reach a playable Linux/Vulkan DDNet 0.6/0.7 client where **≥ 90% of all In-Scope Core Registry Groups** in `docs/CLIENT.md` are promoted to **Verified Group** status (as defined in `GLOSSARY.md`), handing off each clarified area to `/to-spec` → `/to-tickets` → `/implement-spec`.

## Notes

- **Domain**: Rivive (Rust + Vulkan DDNet/Teeworlds 0.6/0.7 client, ported against DDNet 20.4 `81a2cb137`).
- **Standing skills**: Consult `GLOSSARY.md` (`domain-modeling`) and `grilling` on every HITL ticket; use `research` for AFK primary-source tickets.
- **Mode**: Plan decisions, not code. Once a cluster of decisions clears, hand off to `/to-spec`.
- **Tracker**: Local markdown under `.scratch/verified-90-port/` (GitHub Issues are disabled on `batyka2001/Rivive`).

## Decisions so far

- [07: Console and menus](./issues/07-decide-console-settings-and-menus.md#implementation-notes) is in progress. The current help inventory has 113 commands and 389 settings. Defaults and bounds match for 222 of 229 numeric settings. Comparisons at 1280x800 cover the browser, pause menu, settings, demo controls and library, local console and two-player race scoreboard. See the [port log](../../docs/PORT-LOG.md) for differences and test coverage.
- [06: Prediction and visuals](./issues/06-decide-physics-antiping-and-visuals.md#answer): dynamic lead below 50 to 65 ticks, first predicted hook exit, UDP jitter and matched demo frames. The paired server-position test and DDNet correction comparison are distinct.
- [05: Network and 0.7](./issues/05-decide-network-07-and-protocol.md#answer): retain executable checksums, exclude example handlers, accept the two-server redirect matrix, normalize world deaths and share addressed notices across Main and Dummy.
- [01: Scope, verification and delivery order](./issues/01-in-scope-registry-cutoff.md#answer): 50 of 55 groups required, excluding only group 51. Start with networking and audit evidence in wave 7.

- Destination & scope boundary settled in charting session (2026-12-25): target is ≥ 90% **Verified Groups** across **In-Scope Core** on Linux/Vulkan; canonical terms recorded in [`GLOSSARY.md`](../../GLOSSARY.md).
- [02: Protocol research](./issues/02-research-protocol-checksum-and-07.md) identified six 0.7 scenarios and the `MyOwn*` examples. [0.10.50](../../docs/PORT-LOG.md#редактор-звук-карт-и-контрольные-суммы-протокола-в-01050) implemented checksum replies over the Rivive executable. Compatibility with DDNet C++ memory layout remains a separate question.
- [03: AntiPing and CFlow](./issues/03-research-antiping-and-cflow.md): see [06](./issues/06-decide-physics-antiping-and-visuals.md#comments) for the strict prediction bound, ambiguous hook teleports and visual checks.
- [04: Research missing console commands and 38 settings from INTERFACES.md](./issues/04-research-commands-and-settings-audit.md): 15/38 settings are out-of-scope, 3 are P1 (`cl_timeout_seed`, `ui_color`, `ui_close_window_after_changing_setting`), `leak_ip_address_to_all_servers` is P2, and 42/51 `MENUS.md` gaps are false positives ([notes](./research/04-commands-and-settings-audit.md)).

## Not yet specified

- Assign individual scenarios to the agreed waves, including cross-cutting groups such as notifications and MP4 export.
- Engineering environment guardrails (CI / clippy / test hooks via `/retro`) to prevent regressions once `/implement-spec` waves begin.

## Out of scope

- **Group 51 (Auto-updater, Steam & Discord integrations)**: ruled out of scope for the 90% Linux/Vulkan playable client milestone.
- **Decorative map editor tools**: decorative layers, quads, envelopes, map resources, and UI placement of sound sources (existing gameplay layer editing stays as-is).
- **Full DDNet i18n catalog & OpenGL-only settings**: keep RU/EN localization; exclude OpenGL settings inapplicable to the Vulkan backend.
- **Windows build & cross-platform parity**: deferred to a separate follow-up effort after the Linux/Vulkan milestone.
