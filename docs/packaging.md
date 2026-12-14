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

安装验证：

```bash
sudo rpm -i dist/*.rpm      # 或 sudo dpkg -i dist/*.deb
mdoxide --version
```

## Windows

`installer/windows/mdoxide.nsi` 为 NSIS 脚本，默认安装到 `%ProgramFiles%\MDOxide`（ARM64 为 `%ProgramFiles%\MDOxide ARM64`），创建桌面与开始菜单快捷方式，并注册卸载项。安装位置写入卸载键的 `InstallLocation`；后续安装通过 `InstallDirRegKey` 读取并记住自定义目录（旧版本无 `InstallLocation` 时从 `UninstallString` 推导），升级时清理旧目录旧文件。`/DVERSION` 为必填参数。

```powershell
cargo build --release --locked
makensis /DVERSION=0.9.0 installer/windows/mdoxide.nsi
```

## GitHub Actions

打 tag 触发 `.github/workflows/release.yml`：

```bash
git tag v0.9.0 && git push origin v0.9.0
```

流程：
1. `version-check` 校验 tag（去掉 `v`）与 `Cargo.toml` 的 `version` 一致，不一致直接失败
2. Ubuntu 22.04 构建 release，生成 DEB + RPM
3. Windows 构建 release，调用 makensis 生成安装包（版本取校验后的 `Cargo.toml` 版本）
4. 发布前校验 DEB 的 `Version`、RPM 的 `%{VERSION}` 与 Windows 安装包文件名均等于该版本；随后将全部产物作为 Release 附件上传

> 签名（Windows Authenticode / RPM GPG）尚未接入；M5 收尾时补。

## 元数据维护

- 应用 ID：`dev.mdoxide.app`
- 桌面文件：`assets/linux/dev.mdoxide.app.desktop`
- AppStream：`assets/linux/dev.mdoxide.app.metainfo.xml`
- 图标：`assets/icons/icon_*.png`（eframe 运行时）、`assets/icons/windows/app.ico`（Windows 资源）
- 版本号唯一来源：`Cargo.toml` 的 `version`（发布 tag 必须为 `v<version>`）
