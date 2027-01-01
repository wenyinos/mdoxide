# 构建 MDOxide

目标平台：Linux（主）、Windows。macOS 不在支持范围内。

## 环境要求

- **stable Rust**（版本由 `rust-toolchain.toml` 指定）
- **Git**
- Linux 打包按需安装 `cargo-deb` / `cargo-generate-rpm`（见 [`docs/packaging.md`](packaging.md)）

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustc --version && cargo --version
```

### Linux（Fedora）

```bash
sudo dnf install gtk3-devel libxkbcommon-devel wayland-devel \
                 libxcb-devel fontconfig-devel
```

Debian/Ubuntu 对应：

```bash
sudo apt install build-essential pkg-config libgtk-3-dev \
                 libxkbcommon-dev libwayland-dev libxcb1-dev libfontconfig1-dev
```

### Windows

- Visual Studio Build Tools 2019+（C++ 工作负载）
- NSIS（打包安装程序时需要，见 [`installer/windows/mdoxide.nsi`](../installer/windows/mdoxide.nsi)）

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools
```

## 常用命令

```bash
cargo run                     # 开发运行（debug）
cargo run --release           # 开发运行（优化）
cargo build --release         # 产物：target/release/mdoxide（Linux）/ mdoxide.exe（Windows）
cargo test --release          # 单元测试（约 1800 通过 / 2 忽略；以 CI 实际输出为准）
cargo check                   # 快速类型检查
cargo clippy --release        # 静态检查（Clippy 告警已清零；CI 以 -D warnings 作为门禁）
cargo fmt                     # 格式化
```

## 构建产物与体积

release 构建启用 LTO 与单 codegen unit；CI 的 `release.yml` 通过 `CARGO_PROFILE_RELEASE_STRIP=symbols` 在构建阶段剥离符号（本地 `cargo build --release` 默认不 strip，以避免杀毒软件误报），`cargo deb --no-build --no-strip` 不会二次剥离。Linux 包体积以 CI 实际产物为准。

## 打包

| 平台 | 格式 | 工具 |
|------|------|------|
| Linux | RPM | `cargo-generate-rpm` |
| Linux | DEB | `cargo-deb` |
| Windows | NSIS | `installer/windows/mdoxide.nsi` |

> 旧 上游 时代的 MSI（`wix/`）与 PortableApps（`portable/`）配置已移除。

## 常见问题

**Q: 启动报 GTK / 显示相关错误？**
确认已安装 GTK3 开发包与 Wayland/X11 开发包；Wayland 下如需 X11 兼容可设置 `WAYLAND_DISPLAY=` 强制走 X11。

**Q: 中文显示为方块？**
已内置思源黑体（Source Han Sans），正常无需安装系统 CJK 字体；若自定义字体缺少字形，可在设置中切换回内置字体或指定系统字体。
