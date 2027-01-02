# 打包与发布

目标产物：Linux RPM / DEB，Windows NSIS 安装包。macOS 不发布。

## 本地打包（Linux）

```bash
cargo install cargo-deb cargo-generate-rpm
./scripts/package-linux.sh            # 构建并打包
./scripts/package-linux.sh --skip-build  # 复用已有 target/release/mdoxide
```

脚本会先检查 `cargo-deb` 与 `cargo-generate-rpm` 是否存在（缺失立即非零退出），清理 `target/debian` 与 `target/generate-rpm` 后重新生成，核验本次 DEB/RPM 文件名包含 `Cargo.toml` 版本，再清理 `dist/` 中同类旧包并复制新产物。

产物在 `dist/`：

| 文件 | 说明 |
|---|---|
| `mdoxide-editor_*.deb` | 安装到 `/usr/bin/mdoxide`，附带桌面文件与图标 |
| `mdoxide-editor-*.rpm` | 同上，RPM 元数据在 `Cargo.toml [package.metadata.generate-rpm]` |

Linux 运行时依赖（DEB 由 `depends = "$auto, libxkbcommon-x11-0"` 声明，RPM 由 cargo-generate-rpm 记录自动依赖）：GTK3、X11/Wayland、fontconfig 与 `libxkbcommon-x11-0`（Wayland/X11 输入）。

安装验证：

```bash
sudo rpm -i dist/*.rpm      # 或 sudo dpkg -i dist/*.deb
mdoxide --version
```

## Windows

`installer/windows/mdoxide.nsi` 为 NSIS 脚本，默认安装到 `%ProgramFiles%\MDOxide`（ARM64 为 `%ProgramFiles%\MDOxide ARM64`），创建全用户（`all`）桌面与开始菜单快捷方式，并注册双引号卸载项与安装元信息。安装位置写入卸载键的 `InstallLocation`；`.onInit` 通过 `SetRegView 64` 优先并回退 `SetRegView 32`（`WOW6432Node`）读取旧目录（无 `InstallLocation` 时从 `UninstallString` 推导），升级时检测运行占锁并清理旧目录、旧 `current` 快捷方式与 32 位旧卸载键。`/DVERSION` 为必填参数。

```powershell
cargo build --release --locked
makensis /DVERSION=0.9.10 installer/windows/mdoxide.nsi
```

## GitHub Actions

打 tag 触发 `.github/workflows/release.yml`：

```bash
git tag v0.9.10 && git push origin v0.9.10
```

流程：
1. `version-check` 校验 tag（去掉 `v`）与 `Cargo.toml` 的 `version` 一致，不一致直接失败
2. `test-gate` 在 Linux 执行 `cargo test --locked -- --test-threads=1`
3. Ubuntu（x86_64 在 `ubuntu-22.04`，aarch64 在 `ubuntu-22.04-arm`，基线一致）启用 `CARGO_PROFILE_RELEASE_STRIP=symbols` 构建 release，生成含 AppStream metainfo 的 DEB + RPM（`cargo deb --no-build --no-strip` 与 `cargo generate-rpm`）
4. Windows（x64 / arm64）构建 release，调用 makensis 生成安装包（版本取校验后的 `Cargo.toml` 版本）
5. 发布前使用 `shopt -s nullglob` 断言 DEB/RPM 各恰好 2 个，并校验 DEB 的 `Version`、RPM 的 `%{VERSION}` 与 Windows 安装包文件名均等于该版本；随后生成 `checksums.txt` 并将全部产物作为 Release 附件上传

> 签名（Windows Authenticode / RPM GPG）尚未接入；M5 收尾时补。

## 元数据维护

- 应用 ID：`dev.mdoxide.app`
- 桌面文件：`assets/linux/dev.mdoxide.app.desktop`
- AppStream：`assets/linux/dev.mdoxide.app.metainfo.xml`
- 图标：`assets/icons/icon_*.png`（eframe 运行时）、`assets/icons/windows/app.ico`（Windows 资源）
- 版本号唯一来源：`Cargo.toml` 的 `version`（发布 tag 必须为 `v<version>`）
