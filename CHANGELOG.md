# Changelog

Notable changes in each OpenLogs release. Earlier releases are described on the [releases page](https://github.com/Shaydera/OpenLogs/releases).

## 0.4.1 - 2026-12-14

0.4.0 was only out briefly, so this release lists its changes again.

### Highlights

- **Player overview.** See how a player was set up for a pull: their stats at pull start, their gear with item level, enchants and gems, and their full talent trees (Retail's class, hero and spec trees; WoW Forever's three trees). Small panels beside it show damage done, healing, damage taken, deaths, interrupts and dispels, each linking to the full view.
- **Setup table on the Overview tab.** Every player's spec, item level, talents and gear at a glance, grouped by role, with one click into a player's overview.
- **Focus a player across all tabs.** Click a name to focus that player. Overview, Damage Done and Healing then show their pages, the other tabs narrow to them, Deaths opens their first death and Replay selects them. Switch players from the player chip in the filter line, or clear the focus with ×.
- **Back, forward and quick pull switching.** The mouse back and forward buttons, Alt+Left/Right and the browser buttons step through the pages you visited in a log. The pull in the breadcrumb opens a menu of all pulls, and ‹ › step to the previous or next pull of the same boss or run. Your tab, view, death cutoff and focused player come along.

### Improvements

- The death cutoff number can be edited right in its chip, with step arrows. Changes apply as you type.
- The enemy list and the enemy page show amounts in k or M, whichever fits, like the player page.
- "Compare with…" shows each pull's start time.
- The player overview loads faster.

### Fixes

- WoW Forever items show their names again. In 0.4.0 many of them showed only their item ID, because part of the game data download had failed.

### Good to know

- Gear, stats and talents are shown for Retail and WoW Forever logs.
- Logs you opened with 0.3.1 or earlier are indexed again the first time you open them.

**Full Changelog**: https://github.com/Shaydera/OpenLogs/compare/v0.3.1...v0.4.1

## 0.4.0 - 2026-12-13

Listed under 0.4.1, which fixes WoW Forever item names and was released right after it.
