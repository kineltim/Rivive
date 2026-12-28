# 07: Decide console commands, settings, and menu audit closure

Type: grilling
Status: claimed
Blocked by: 01, 04

## Question

Using the classification from [04: Research missing console commands and 38 settings from INTERFACES.md](./04-research-commands-and-settings-audit.md) and [01: Define In-Scope Core cutoff and Verified Group criteria](./01-in-scope-registry-cutoff.md):

1. Which of the 3 missing commands (`benchmark_quit`, `dbg_lognetwork`, `leak_ip_address_to_all_servers`) and 38 missing settings do we implement vs formally document as `Out of scope` / Vulkan-inapplicable?
2. What closes the `docs/MENUS.md` button/range audit so menu/settings **Registry Groups** can move to **Verified Group**?

## Implementation notes

**Browser, pause and Appearance.** Compared both clients at 1280x800, including the six Appearance tabs. The local server accepted a connection via the browser address field. `settings_gui.sh` covers the two persistent hook modes and reopening settings in a live game. Font rendering, preview assets, chat examples, modal dialogs, the demo player and other settings pages still differ. The numeric audit now matches 219 of 229 defaults and ranges.

**Playback and Sound.** Compared the open demo timeline and the ten sound switches and five volume sliders. The playback camera button still locks the view instead of selecting automatic camera tracking. Game, chat and music volume now default to 30. The numeric audit matches 222 of 229 defaults and ranges.

**2026-12-26.** All three commands already exist. The benchmark now writes DDNet frame records in microseconds. The three P1 settings in [04](../research/04-commands-and-settings-audit.md) are implemented. The current inventory has 388 of 423 settings. Keep the remaining 35 visible until their individual exclusions or implementations are checked. In particular, Vulkan uses both the texture LOD bias and render thread count in DDNet.

**Start menu and HUD.** Added the News pane and `ui_unread_news` (389 of 423 settings). At 1280x800 the start menu matches the reference button positions. The language page supports English and Russian. The browser, pause menu, demo panel, nameplates and individual settings pages still need visual comparisons. Tutorial currently opens a filtered server list. The local server test checks the hook preview flag across a Dummy switch. The straight preview through tees is a requested visual difference.

**Evidence.** [Port log](../../../docs/PORT-LOG.md) covers timeout recovery with a fresh client, authorized option forcing, six unlimited sliders and comparisons at 1280x800. Tests cover assignment of an extra key, demo folder navigation and file operations, console input and scoreboard actions on a local server. Keep the issue claimed while the remaining settings, modal dialogs, touch editor, browser actions and visual differences are under review.

**2026-12-27.** Compared the password retry prompt at 1280x800. Tested password correction, folder rename, nonempty folder protection, a named MP4 export, ghost loading from the filtered list and RCON add, force and remove on a local server. The separate G and V panels retain Rivive controls. Export requires a free filename. Speed, start paused, playback auto camera, remaining settings and browser actions are still open.

**Tutorial.** Replaced the text filter with selection by official DDNet Tutorial address, player capacity and latency. Tested the selector with fixture entries and the local fallback with a real server through Shift-click. Public connectivity remains for issue 08.

**Demo camera and rendering.** The player now toggles recorded camera settings on the original perspective. Tested a 1.75 zoom recording on loopback and compared audio and video durations at five export speeds. Background rendering supports all 22 speeds and pause. Interactive camera changes during export remain separate in `start_video`.

**Home and navigation.** Compared both clients at 1280x800 with a running server and a fresh demo library. `R` starts and stops an isolated Tutorial server, `J` joins it. The server survives disconnects. The browser now shows up to five favorite community tabs after the directory loads. Live community icons still need a visual check.

**Quad editing.** Checked `ed_align_quads` and `ed_show_quads_rect` in the editor with a real save, reload and playtest. Inventory now covers 391 of 423 names. The editor still needs the original panel layout, envelope preview and group transforms.

**Chat preview.** Compared English previews at 1280x800 for widths 200 and 120 and the friends filter. Both clients wrap the last word of the repeated message at 120 and reduce the font size to 48. The console minimum remains 140. Tee size and font metrics still differ.

**Seasonal skins.** Compared both Tee tabs on local December 26 at 1280x800. `events` changes the equipped skin and eye previews while catalog entries keep their original sheets. Inventory covers 392 of 423 names. Numeric checks match 224 of 231 settings.

**Logging.** `logging_gui.sh` checked filters and file lifetime across four starts. Only .log and .txt names inside rivive/logs are allowed. Early stderr diagnostics are separate. Coverage is 397/423 names and 228/235 numeric matches.

**Presentation and menus.** Weston at 3440x1440 and 144 Hz reproduced the OpenGL cap. Both desktop GL and GLES exceeded 600 submitted frames per second with VSync off on the RX 580. Compared all 11 settings tabs and the editor on isolated 1280x800 displays. `editor_gui.sh` now saves through File and verifies the portal by replaying the edited map on a local server. The editor still uses a tile palette instead of the original group tree. Language coverage, envelope editing and browser filters remain partial.

**Menu traversal.** Compared settings, six appearance sections, six asset tabs, browser toolboxes and six pause tabs by mouse on separate 1280x800 displays. Tested the compact filter buttons, favorite tab reset, friend entry and server info clipboard. Browser player skins, country and type ordering, language catalog and editor panels still differ. The pause comparison used an empty ghost list and did not cast a vote.

## Comments

**Server details and editor.** The player list and F6 dialog now use skins from master data. Checked both views on a dedicated display, including a 128-player roster. `ed_auto_map_reload` reloaded an edited tile on an authenticated local server. The connected editor still requires console commands. The inventory covers 398 of 423 setting names and 113 of 113 command names. Defaults and both limits match for 229 of 236 tested integer settings.

**Registry review.** Groups 7, 11, 15 and 37 have server evidence in `docs/PORT-LOG.md`. The registry now marks 12 groups verified for their listed scenarios. Keep this issue open for remaining menu differences and settings.
