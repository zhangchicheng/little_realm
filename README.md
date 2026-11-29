# Little Realm

A hand-drawn village builder and tower-defense game made with Bevy. Gather resources, recruit knights and archers, and defend your castle against eight waves of raiders.

## Build and run

Install Rust with rustup, then run from the project directory:

```bash
cargo run
```

The included toolchain file selects Rust 1.97.1. The first build downloads dependencies. Assets are included; no launch scripts are needed. A desktop session and a Vulkan-capable graphics driver are required. Linux also needs C build tools, `pkg-config`, and ALSA, X11, and Wayland development libraries.

Use `cargo run --release` for an optimized build, or `cargo build --release` to compile without launching.

## How to play

Choose **Start Game**. Build lumber camps in forests, farms on open ground, and quarries beside mountains. Add houses, recruit soldiers, and place towers near the bridges. Upgrade and repair your defenses, and keep your main castle standing through all eight waves.

| Action | Control |
| --- | --- |
| Select, build, or use a button | Left click |
| Pan / zoom the map | Left drag / mouse wheel |
| Select a group / order it to move | Right drag / right click |
| Build / recruit | Bottom-left buttons |
| Upgrade, repair, or demolish | Buttons beneath the selected building |
| Pause / change speed | Space / Tab |
| Cancel selection or building | Esc |
| Save / load | F5 / F9 |

Saves are stored in `saves/greybrook.json`.

See [Project layout](docs/project_layout.md) for directory and naming conventions. Asset licenses are in `licenses/`; audio credits are in [audio_sources.json](docs/audio_sources.json).
