# 参与 MDOxide 开发

## 环境

stable Rust（`rust-toolchain.toml` 指定），Linux 需 GTK3 / xkbcommon / Wayland 开发包。详见 [`docs/building.md`](docs/building.md)。

## 提交前检查

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings -A unknown_lints -A float_literal_f32_fallback
cargo test --locked         # 必须全绿（约 1790 通过 / 2 忽略；以 CI 输出为准）
```

静态检查说明：v0.9.7 后已把 Clippy 基线告警（此前 388 条输出、368 处）清零，CI 现以 `-D warnings` 作为门禁，新增代码应保持零新告警；CI 还会执行 `cargo audit` 检查依赖安全公告。

## 原则

- **一次提交一件事**，提交信息用 `feat:` / `fix:` / `refactor:` / `docs:` / `chore:` 前缀
- **不引入 WebView / Electron / JS 运行时**——这是项目的硬约束
- **内核改动必须带测试**：`src/editor/`、`src/markdown/`、`src/state/` 的编辑/撤销/持久化路径
- **不动未涉及的文件**，不顺手重构，不新增「为未来预留」的抽象
- **UI 与状态代码放独立模块**：`src/state/`、`src/markdown/editor/`、`src/markdown/widgets/`、`src/ui/` 均已按领域拆分；新增功能放进对应模块，不要重新堆回聚合文件
- 新增依赖前先说明理由；默认拒绝为小功能引入大依赖

## 上游关系

本项目的代码基座来自一个 MIT 协议的 egui 编辑器（署名见 [`NOTICE`](NOTICE)）。仓库保留了名为 `upstream` 的 remote，仅用于挑选底层修复：

```bash
git fetch upstream
git cherry-pick <commit>      # 不要直接 merge 上游 UI 改动
```

品牌、UI 与打包配置属于本项目自有改动，不与上游同步。

## 许可证

提交即表示同意以 MIT 协议授权你的贡献。
