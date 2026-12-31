# MDOxide 路线图

以「用 Rust 复刻 MarkText 的编辑体验」为唯一目标，分六个里程碑推进。已完成并随 `v0.9.5` 落地的审查整改方案见 [`docs/plans/v0.9.2-代码审查与优化实施方案.md`](docs/plans/v0.9.2-代码审查与优化实施方案.md)。

## 已完成

- **M0 基座**：Fork 上游项目（MIT），全仓改名，修复上游 42 个测试编译错误，修复会话恢复的数据丢失缺陷
- **M1 稳定与裁减**：保存原子化（临时文件 + fsync + rename）、AST 缓存 Arc 化、移除 Git 集成、移除 Nix/Release 工作流与 84MB 测试数据
- **M2 外观重塑**：
  - ✅ MarkText 亮/暗配色、`#409eff` 强调色、720px 居中阅读栏
  - ✅ 内置思源黑体（子集，Regular 3.5MB + Bold 3.6MB）
  - ✅ 标签栏按行居中，保留拖拽排序
  - ✅ 侧边栏三页签（大纲 / 文件 / 搜索），其余面板收进溢出菜单
  - ✅ 打字机模式（原始 + 渲染）、专注模式、选区浮动格式条
- **M3 交互对齐**：
  - ✅ 打字机/专注模式、选区浮动格式条、标题/引用源码标记淡显
  - ✅ MarkText 键位表（Ctrl+B/I/K、Ctrl+1–6、Ctrl+Shift+B/N、Ctrl+Q）
  - ✅ IME 组合输入：预编辑/提交/取消状态机、预编辑绘制、候选窗定位（6 项自动化测试覆盖，含 `ui()` 端到端路径）
  - ✅ fcitx5 真机走查（Wayland）：预编辑、候选窗、组合中 Backspace、空格提交、Esc 取消、连续组合均通过
- **M4 导出与扩展**：
  - ✅ emoji 短代码渲染
  - ✅ RaTeX 数学公式：编辑器内渲染 + HTML/PDF 导出（PNG 嵌入；暗色 HTML 自动反色）
  - ✅ 导出走查：中文、代码块、表格、链接、任务列表、公式、Mermaid（HTML flowchart SVG）均通过视觉验收
  - ✅ PDF 修复：内置思源黑体、CJK 断行与行首禁则、绘制状态泄漏、行内公式行高、链接颜色与下划线
  - 决策：保留 krilla 后端，不切换 typst
  - 已知限制（PDF v1）：Mermaid 输出为代码块、图片为占位符、无 bidi 重排

## 进行中

- **M5 发布**：
  - ✅ 偏好设置面板：Appearance / Editor / Files / Keyboard / Terminal / About 六区已覆盖主要配置
  - ✅ README 中英文更新（M0–M4 完成、功能清单、PDF 已知限制）
  - ✅ release 构建通过：未压缩 51MB，xz 压缩后 18.3MB（达到 ≤20MB 分发包目标）
  - ✅ 大文件实测：15MB / 36 万行 Markdown 后台加载，峰值 RSS 约 564MB，加载期间 UI 不阻塞
  - ✅ 打包配置：DEB / RPM / NSIS 与 release workflow 就绪
  - ✅ v0.1.0 已发布（Linux RPM/DEB）
  - ✅ v0.1.2：汉化补全、启动跟随系统语言、默认字号与字体可读性、Windows NSIS 修复；产物由 release workflow 直接发布
  - ✅ v0.2.0：Duskfox Blurred 主题与透明背景、全新图标、GitPages 主页、竖版海报、发布页模板与 checksums
  - ✅ v0.3.0：MarkText 界面复刻（汉堡菜单标题栏、移除 ribbon/状态栏）、表格换行与行高修复、1.6 倍行距
  - ✅ v0.3.1：标题栏恢复视图切换/设置快捷按钮，禅模式保留标签页
  - ✅ v0.3.2：Linux/Windows 增加 ARM64 构建；修复标题栏视图切换与字数叠加；恢复专注模式按钮
  - ✅ v0.5.0：修订号驱动的编辑器/缓存同步、单一外部变更入口、启动恢复收敛、索引/代码执行/导出安全边界
  - ✅ v0.5.1：Raw/预览文本右键菜单，预览“复制全部/复制为 Markdown”
  - ✅ v0.6.0：stable 工具链、耐久原子写、恢复后台写、索引 debounce、Raw 操作级撤销
  - ✅ v0.6.5：正文所有权收敛到 `Document`、`state.rs` 按领域拆分（document/editor_session/ui_state/workspace）
  - ✅ v0.8.0：同步上游 Ferrite v0.3.1 可移植项（HTML 子集、Mermaid 第二波/gitGraph、块导航、字体/终端、设置搜索、文件树、原生标题栏、Linux 主选区）
  - ✅ v0.8.1：UI 缩放持久化、编译告警清零（移除重构遗留死代码、迁移废弃 egui API）
  - ✅ v0.8.5：移植 MarkText 0.24.0-dev 特性（脚注、标题折叠、slash 菜单、emoji 补全、表格棋盘、图片缩放、标题锚点、取消链接、复制为 HTML、图片工具、快捷键搜索）
  - ✅ v0.8.6：移植上游 Ferrite 0.3.2 修复（换行行光标保持、表格字形墨迹溢出）
  - ✅ v0.8.7：更新检查四段版本比较（同步上游 PR #220）
  - ✅ v0.9.0：按代码审查报告修复 17 项数据安全、可靠性与发布问题（保存守卫/磁盘冲突/查找替换撤销/导出/终端/单实例/版本校验等）
  - ✅ v0.9.1：测试配置目录隔离（`cargo test` 不再覆盖真实配置）；配置内容未变化时跳过写入以保护 `.bak`
  - ✅ v0.9.2：同步 Ferrite #207 安全替换保存与 #193 解析测试；修复 Linux CI 进程组误杀；依赖清理第一阶段（移除 `krilla-svg`/`poll-promise`/`palette`，关闭 `comrak` 默认特性）
  - ✅ v0.9.5：全仓审查整改 Phase 1–4 落地（UTF-8/安全导出/IPC/更新/终端布局加固、有界 LRU 缓存与清零字体 `Box::leak`、死代码与 5 空壳语言清理、CI/Release 门禁加固、移除 `Tab` `DerefMut`、7 组巨型文件模块化拆分与 30+ 高风险单测补强）
  - ✅ v0.9.6：修复 R/V 普通模式正文靠左；最大行宽新增 `Auto` 自适应（70%，720–1200px）；分屏移除深色分隔条
  - ✅ v0.9.7：修复 V 模式 `$...$` / `$$...$$` 公式渲染（行内基线对齐、块级居中缩放、点击编辑）；V 模式正文行高调整为 1.8×（Raw 保持 1.6×）
  - ✅ v0.9.8：标题/表格单元格公式渲染；渲染视图跨块选区；段落编辑态行内标记折叠；移除 LSP 客户端；依赖刷新与 `cargo audit`；Clippy 基线清零与 `-D warnings` 门禁；打包声明补齐

## 已知限制

- 行内标记折叠目前仅覆盖渲染视图的段落格式化块编辑态（标题、列表与表格单元格仍编辑原始标记）
- PDF v1：Mermaid 输出为代码块、图片为占位符、无 bidi 重排
- 不支持 macOS
- Windows Authenticode / RPM GPG 签名尚未接入
- `Document.content` 仍为 `String` 与 Raw `Rope` 双份同步（P1-01 阶段 B 待迁移）

## 明确不做

- macOS 平台支持
- Nix / NixOS 打包
- WebView、Electron、JavaScript 运行时
- PlantUML 渲染（首版）
- 拼写检查（产品决策取消，不进入任何里程碑）
- LSP 集成（已移除；源码与设置项不再包含 LSP 客户端）
