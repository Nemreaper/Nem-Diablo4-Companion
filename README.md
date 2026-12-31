# Nem Diablo 4 Companion

Solo-first local desktop companion for **Diablo IV (*Lord of Hatred*, Season 16)** built in pure Rust (`eframe` / `egui`). Tracks your character continuously from **Level 1 (`0 Paragon`)** through **Endgame (`Lv 70+`, Pit Push & Bossing)** with an embedded offline Season 16 catalog, interactive vector Skill Tree and rotated 5-board Paragon canvases, class-adaptive Paper Doll checklists, inline 7-slot Talisman & Charms tracking, Cloudflare-safe `diablo.trade` deep-links with 1-click affix copy chips, native Diablo IV Loot Filter Preset copying, and an Always-on-Top Compact Mini-Bar.

## Blizzard Terms of Service & Privacy Guarantee

- **Zero memory reading & zero game hooks** — never reads Diablo IV process memory, never attaches DLLs or DirectX/Vulkan hooks, and never modifies Diablo IV installation or OneDrive folders.
- **Zero game automation** — no synthetic keystrokes, clicks, overlays injecting inputs, or macros.
- **Cloudflare-safe `diablo.trade` deep-links** — never scrapes, proxies, or bypasses anti-bot protections on `diablo.trade`. Clicking a trade button constructs a verified offline `https://diablo.trade/...` URL locally and opens it in your default browser, paired with 1-click affix copy chips.
- **Strictly user-initiated Maxroll imports** — HTTPS fetches against `maxroll.gg` / `planners.maxroll.gg` run ONLY when you explicitly click **`+ Import`** or **`Attach Companion Guide`**, bounded by a `2 MiB` cap, strict host/redirect validation, and a `>= 300s` local cache. Zero background polling, zero accounts, zero telemetry.
- **SHA-256 verified Option A1 self-updater** — update checks against GitHub Releases run ONLY when you click **`Check Updates`** in Settings or opt in to the non-blocking startup check toggle. Downloaded archives are strictly verified against `SHA256SUMS.txt` before in-place swap.

## Level 1–70 Leveling + Endgame Overview (`Ctrl+1..4`)

Every bundled Season 16 **Starter Preset** (*Blessed Hammer Paladin*, *Apocalypse Warlock*, *Crushing Hand Spiritborn*, and *Barrage Rogue*) launches offline at **Level 1 · 0 Paragon** on its earliest **Leveling Stage** and transitions smoothly into **Endgame (`Lv 70+`)**:

- **Persistent Collapsible Command Rail** — groups `LEVELING (Lv 1–70 · 0 Paragon)` stages above `ENDGAME (Lv 70+)` milestones alongside manual Level (`1–70`) and Paragon (`0–400`) counters, Gear Checklist completion, and a compact Class Mechanic + Mercenary summary. Collapses cleanly to `36px` on compact screens (`960x600`).
1. **`1. Build Guide`** — In `Leveling` phase, highlights leveling Skill Bar unlocks, **Codex Aspect Priorities**, the `Lv 15` Class Mechanic unlock cue, and early Tempering goals while muting Endgame War Plans (`Unlocks at Level 70`). In `Endgame` phase, unlocks full Class Mechanics across all 8 classes, Mercenary Pairing, active War Plans, Elixirs/Incense, coaching notes, and 1-click Priority Gear jumps straight to Tab 4.
2. **`2. Skill Tree`** — Full offline vector Skill Tree canvas with cursor-centered zoom/pan, skill search, a docked right-hand Skill Step Ledger, Leveling Stage budget caps (`15 / 30 / 45 / 60 / 70` or native Maxroll steps), strictly ONE `NEXT` point callout, click-to-toggle nodes, respec refund tracking, and `Mark Step Taken`.
3. **`3. Paragon`** — Cleanly gated during `Leveling` (`Paragon Unlocks at Level 70 · 0 Paragon`) with an optional read-only **`Preview Endgame Paragon`** toggle. In `Endgame`, renders up to 5 rotated `21x21` Paragon Boards with facing-gate attachment bridges, toggleable Glyph diamond radius overlays (`3`/`4`/`5`), 1-click `B1..B5` board centering chips, single `NEXT` BFS pathing, and `Mark Board Taken` / `Mark Step Taken`.
4. **`4. Gear & Trade`** — Full-width single-row **Loot Filter Preset** copy bar (`Maxroll Light` / `Medium` / `Strict` + local Custom filters with `Options > Gameplay > Open Loot Filter > Import` instructions) above a 50/50 split:
   - **Class-Adaptive Paper Doll + 7-Slot Talisman Tray** (`2` standard weapons, `3` Rogue weapons, or `4` Barbarian weapons + 8 armor/jewelry slots + inline Horadric Seal & 6 Charms with active set bonuses, muted until Endgame during Leveling).
   - **Stacked Slot Inspector** with phase-aware target priorities, Greater Affixes (`*`), Masterworking (`0–25`), Horadric affixes, Gems vs. Runewords (`Ritual + Invocation`), Cloudflare-safe `diablo.trade` deep-links + 1-click copy chips, and phase-scoped per-slot checklists (`Found`, `Aspect`, `Tempered`, `Masterwork`, notes).
- **Always-on-Top Compact Mini-Bar (`540x46`)** — single-row always-on-top bar showing active Progression Profile, Level & Paragon counters, next Skill or Paragon cue, 1-click Loot Filter copy, and `Expand`.
- **Quiet Settings Gear Popover (`380px`)** — `diablo.trade` default Realm (`Seasonal`/`Eternal`) & Mode (`Softcore`/`Hardcore`), editable **Trade Filter Template** with offline paste-a-browser-URL calibrator and Reset, Maxroll cache entry count & clear button, opt-in startup update check toggle, and manual Option A1 **`Check Updates`**.

## Installation & Checksum Verification

Download the latest release from [GitHub Releases](https://github.com/Nemreaper/Nem-Diablo4-Companion/releases/latest):

- **Windows Installer (Recommended):** `Nem-Diablo4-Companion-v0.1.0-windows-x64-setup.exe`
  - Per-user install into `%LOCALAPPDATA%\Programs\Nem Diablo 4 Companion` (no administrator prompt required).
  - Preserves your saved builds, checklists, notes, custom filters, and settings in `%LOCALAPPDATA%\NemDiablo4Companion` across upgrades and silent uninstalls.
- **Windows Portable ZIP:** `Nem-Diablo4-Companion-v0.1.0-windows-x64.zip` — extract anywhere and run `NemDiablo4Companion.exe`.

### Verify `SHA256SUMS.txt`

Every release publishes a `SHA256SUMS.txt` file covering all `.zip` and `.exe` artifacts:

```powershell
# Windows (PowerShell) — compare the printed Hash against the matching line in SHA256SUMS.txt
Get-FileHash .\Nem-Diablo4-Companion-v0.1.0-windows-x64-setup.exe -Algorithm SHA256
```

## Build From Source

Requires Rust `1.96.0` (pinned in `rust-toolchain.toml`, Edition 2024):

```sh
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release --bin NemDiablo4Companion
```

## Architecture

- `app/core` (`nem-diablo4-core`) — Pure headless domain library (strictly zero GUI, HTTP, clipboard, or browser dependencies): compiled offline Season 16 catalog, dual-phase Maxroll importer/normalizer, 4 bundled Starter Presets, pure `CompanionSession` command reducer, Skill Tree & `21x21` Paragon geometry engine, Cloudflare-safe `diablo.trade` deep-link builder, Loot Filter preset validator, and `.bak`-backed atomic `state.json` persistence.
- `app/window` (`nem-diablo4-window`, binary `NemDiablo4Companion`) — 4-tab Nem-Obsidian `eframe` desktop shell, Always-on-Top Compact Mini-Bar, Settings gear popover, user-initiated Maxroll HTTPS transport, and pure-Rust SHA-256 verified Option A1 self-updater.
- `tools/compile_catalog` — Offline build-time catalog compiler.

## Attribution & License

- Licensed under the [MIT License](LICENSE).
- Bundled UI fonts (`Barlow` and `IBM Plex Mono`) are licensed under the SIL Open Font License 1.1 (`licenses/Barlow-OFL.txt`, `licenses/IBMPlexMono-OFL.txt`).
- Complete Rust crate and third-party notices live in `licenses/THIRD-PARTY-LICENSES.txt`.
