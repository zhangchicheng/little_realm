# Project layout

```text
assets/
  audio/
    effects/        Combat sounds
    music/          Background music
  buildings/        Static previews and animation sheets by building
  characters/       Animation sheets by character and action
  fonts/            Main and fallback fonts
  palettes/         Color palettes
  terrain/          Ground, rivers, trees, wheat, mountains, and sheep
  ui/               Buttons, panels, cursor, icons, and transitions
docs/               Project notes and audio credits
licenses/           Original third-party asset licenses
src/                Rust game modules
Cargo.toml          Package and dependency configuration
Cargo.lock          Locked dependencies
rust-toolchain.toml Rust toolchain selection
README.md           Build instructions and controls
```

Use lowercase `snake_case` for custom directory and file names. Keep standard
Rust and Git names such as `Cargo.toml`, `Cargo.lock`, and `README.md` unchanged.
Paths used by the game are relative to `assets/` and case-sensitive. Character
files describe their action, such as `characters/knight/idle.png`; building
folders contain `static.png` and, where available, `animated.png`.

`ui/role_glyphs/` contains the current recruitment and construction icons.
`ui/roles/` preserves the three original icons used by palette regression tests.
New runtime assets can be added normally; there is no per-file Git allowlist.

`target/`, `saves/`, `screenshots/`, `dist/`, `exports/`, and `archive/` are local
outputs or backups and are ignored by Git. Original asset packs and the previous
Web project are retained locally in `archive/legacy_project/`. On the development
machine, `exports/github/little_realm/` is the existing publication checkout; a
normal GitHub clone needs only the source tree above.
