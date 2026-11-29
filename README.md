# Little Realm · 小小王国

使用 Bevy 0.20.0 制作的手绘风格塔防经营游戏。收集资源、建造村庄，指挥骑士与弓箭手守住桥梁，抵御八波敌军。

## 本地运行

安装 Rust / rustup 后，在项目目录执行：

```bash
cargo run
```

项目通过 `rust-toolchain.toml` 固定使用 Rust 1.97.1。首次运行需要下载工具链和依赖；游戏素材已包含在 `assets/` 中，无需启动脚本。

需要桌面会话和支持 Vulkan 的图形驱动。Linux 编译时需要 ALSA、X11 / Wayland 等开发库；Debian / Ubuntu 可安装：

```bash
sudo apt install build-essential pkg-config libasound2-dev libudev-dev libx11-dev libxi-dev libxrandr-dev libxcursor-dev libxinerama-dev libwayland-dev libxkbcommon-dev
```

## 操作

| 操作 | 输入 |
| --- | --- |
| 选择士兵、建筑或点击按钮 | 左键轻点 |
| 平移地图 | 左键按住拖动 |
| 框选士兵 | 右键按住拖动 |
| 指挥选中士兵移动 | 右键轻点 |
| 缩放地图 | 滚轮 |
| 展开建造栏 | 左下角房屋按钮或 `B` |
| 招募骑士 / 弓箭手 | 左下角兵种按钮或 `6` / `7` |
| 暂停 / 继续 | `Space` |
| 切换速度 | `Tab` |
| 升级 / 修复 / 拆除所选建筑 | 建筑下方按钮或 `U` / `R` / `Delete` |
| 取消选择或建造 | `Esc` |
| 音乐静音 / 恢复 | `M` |
| 存档 / 读档 | `F5` / `F9` |
| 截图 | `F12` |

存档保存在 `saves/greybrook.json`，截图保存在 `screenshots/`。存档、截图和编译产物不会提交到仓库。

## 文件与验证

- `src/`：游戏逻辑、渲染、界面、本地音频与文件存档。
- `assets/`：运行及测试使用的图片、字体、音频和相关许可说明。
- `Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml`：依赖和工具链配置。

添加游戏素材时，同步更新 `assets/.gitignore` 中的允许条目。

```bash
cargo test --locked
cargo clippy --locked -- -D warnings
cargo run -- --smoke-test
```

无窗口渲染检查可使用 `cargo run -- --headless-smoke`，同样需要可用的 Vulkan 驱动。

## 素材说明

美术素材保留其原始权利归属。Doodle UI 的许可见 `assets/UI/Doodle-UI-Pack/LICENSE.txt`，DejaVu Sans 的许可见 `assets/fonts/DejaVu-LICENSE.txt`。

背景音乐为 RandomMind 的 Medieval: The Bard's Tale，来源记录于 `assets/audio/sources.json`。战斗音效使用提供的 `arrow.wav` 和 `sword.wav`，其来源及许可尚未提供。
