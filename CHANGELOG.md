# 更新日志

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循语义化版本。

## [0.9.10] - 2027-01-02

### 修复

- **点击已转义的标点时光标映射偏移**：`map_displayed_to_raw` 在转义分支返回 `\` 与标点之间的位置，导致点击可见字面标点后输入会拆坏 `\` + 标点转义对；现改为返回反斜杠所在位置，并补充防拆散转义对单测。
- **单实例 IPC 打开文件残留空白“未命名”标签**：`InstanceMessage::OpenPaths` 处理路径前未清理空 Untitled 占位标签；现在仅当路径中含文件时清理，若全部打开失败则补一个空白标签，与冷启动 CLI 行为一致。补齐空标签清理断言测试。
- **链接 label 与 wikilink 别名内的反斜杠转义未反转义**：`[a \* b](url)` 等链接文本此前显示原始反斜杠；新增 `unescape_ascii_punctuation` 仅去掉 `\` + ASCII 标点转义并跳过 label 内 `\]`，同步覆盖 wikilink 别名。
- **Linux 私有内存统计误用 `VmData`**：改为读取 `/proc/self/smaps_rollup` 的 `Private_Clean + Private_Dirty`，`VmData` 是含共享映射的数据段总量，不再作为 private memory 展示。
- **大文档每帧无条件扫描全文行偏移**：`frame_line_offsets` 改为按需惰性计算（`OnceCell`），全缓存命中且无搜索高亮时不再每帧遍历全文构建偏移表。

### 变更

- **清理已下线的实验代码**：删除 `src/markdown/editor/marker_fold.rs`（v0.9.9 起不再参与线上渲染的测试专用模块）。
- **跨块复制处理抽为生产函数**：`handle_cross_block_copy(ctx, selection, content)` 由渲染路径与测试共用，测试不再手抄事件消费逻辑。
- **文档口径校准**：中英文 README 同步为 v0.9.9/v0.9.10 状态；跨块选区与行内标记折叠明确为“本版暂时硬关闭，无用户开关”；公式单元格限制改为精确描述（单 token 行内标记可渲染，跨空白标记可能按纯文本显示）；中文 README 翻译键数 990 → 991 并限定 Mermaid HTML 导出仅 Flowchart 内嵌 SVG。

### 测试

- 新增 `map_displayed_to_raw_never_splits_escape_pair`、`link_label_backslash_escapes_are_literal`、`test_remove_empty_untitled_tabs_removes_blank_untitled_only`、`copy_event_ignored_without_selection`，并重写 `copy_event_produces_copy_text_command` 直接调用生产函数。

## [0.9.9] - 2027-01-01

### 修复

- **P0 中文编辑闪退**：V（渲染）模式编辑中文段落后点击空白或切换块时，`block_source_slice` 可能使用渲染前的旧字节偏移切已被块提交改写的 `self.content`，触发 UTF-8 char boundary panic；Release 的 `panic = "abort"` 又会让整个进程直接退出。现在 `block_source_slice` 统一钳制偏移并用 `str::get` 安全切片，编辑器在帧首保存 `frame_source` 快照供选区、搜索高亮和高度缓存切片共用，帧内检测到内容提交时清空过期选区视图。
- **跨块复制无效**：`egui-winit` 对 `Ctrl/Cmd+C` 只产生 `egui::Event::Copy` 并提前返回，原 `Key::C` 分支是死代码；改为在存在跨块选区时消费 `Event::Copy` 并复制，避免抢占普通 `TextEdit` 的原生复制。
- **表格公式丢失**：`serialize_inline_node` 增加 `Math` 分支，保留 `$...$` / `$$...$$` 定界符，表格单元格公式重新进入测量与渲染分支。
- **预览转义错误**：`parse_inline_markdown` 增加 CommonMark 反斜杠转义处理，闭合定界符查找跳过转义字符，`map_displayed_to_raw` 同步跳过 `\` + 标点对，修复 `\*不是斜体\*` 显示为 `\` + 斜体 + `\` 的问题。
- **特殊标签页英文标题**：`SpecialTabKind::title()` 改走 i18n，新增 5 种语言的 `welcome.title` 键。
- **CLI 空白标签残留**：打开 CLI 文件前统一清理空未命名占位标签；若所有路径打开失败则保留一个空白标签。
- **Linux 内存日志恒为 0**：读取 `/proc/self/status` 的 `VmRSS` / `VmData` 并安全回退。

### 变更

- **跨块选区与行内标记折叠暂设为硬关闭**：当前选区几何基于源码字符比例，无法贴合渲染字形；行内标记折叠尚未保留粗体/斜体/链接样式。v0.9.9 恢复标准 `TextEdit` layouter，跨块选区入口以 `CROSS_BLOCK_SELECTION_ENABLED = false` 关闭、暂无用户开关，待 Galley 几何与 comrak AST 富样式重写完成后再开放。
- **Release 恢复 unwind**：移除 `[profile.release]` 的 `panic = "abort"`，让 Mermaid/字体加载处的 `catch_unwind` 和崩溃恢复重新有效。

### 工程与文档

- 修复 6 个源文件中的 CP437 乱码注释/日志文本（`ΓöÇ`、`ΓòÉ`、`ΓåÆ` 等）。
- README 明确 HTML 导出仅 Flowchart 内嵌 SVG；`docs/building.md` 说明 CI 通过 `CARGO_PROFILE_RELEASE_STRIP=symbols` 剥离、本地默认不 strip。
- `zbus` 升级到 5.19.3，修复 `RUSTSEC-2026-0752`（D-Bus 死锁，medium）。

### 测试

- 新增 `block_source_slice` UTF-8 非边界/越界回归测试、`egui::Event::Copy` 无头测试、真实 Markdown → `TableData::from_node` → 公式 span 链路测试、预览转义测试、CLI 标签清理测试和 Linux RSS 测试。
- 全量测试与 Clippy 由 GitHub Actions Linux/Windows 流水线执行。

## [0.9.8] - 2026-12-31

### 移除

- **LSP 客户端彻底移除**（产品边界决策）：移除 `src/lsp/`、`src/lsp_stub.rs`、`lsp` feature、设置中的 LSP 开关与语言服务器路径覆盖 UI 及 `lsp_enabled` / `lsp_server_overrides` 配置字段（旧配置中的这两项因设置使用 `#[serde(default)]` 而被忽略）；编辑器波浪线诊断与 Mermaid 校验使用的 `DiagnosticEntry` / `DiagnosticSeverity` 抽离至 `src/editor/diagnostics.rs`。LSP 运行时代码、事件轮询与按需启动逻辑一并删除。

### 新增

- **标题公式渲染**：含 `$...$` / `$$...$$` 的标题在 V（渲染）模式下按标题字色/粗体绘制公式图片；点击进入单行编辑显示原始 `$...$` 源码，失焦/切换后按 `#` 级别回写，折叠/锚点/`#` 标记不变。
- **表格单元格公式渲染**：单元格内的 `$...$` / `$$...$$` 在 V 模式显示为公式图片。新增 `CellSpan` 解析与共用的折行测量/绘制/点击映射（`measure_math_cell` / `paint_math_cell` / `math_cell_raw_cursor_at_click`），列宽、行高与绘制一致；编辑态仍为原单元格 TextEdit，提交保持原始 `$...$`。
- **预览跨块选区**：V 模式支持跨段落拖选。新增 `RenderedSelection`（源码字符区间）与 `BlockSelectionView`（块矩形与逐行字符几何），渲染时采集块几何、按字符命中测试并绘制高亮；`Ctrl/Cmd+C` 复制选区对应源码。选中空区间自动清除，选区随滚动/重新渲染同步。
- **行内标记折叠（段落 MVP）**：格式化块编辑态中，光标位于 `**粗体**`、`*斜体*`、`~~删除线~~`、`` `代码` ``、`[标签](URL)` 之外时，成对定界符以透明近零字号折叠宽度，光标进入范围后恢复原始标记；字符索引、撤销与源码保持原样。相关模块为 `src/markdown/editor/marker_fold.rs`，未闭合标记不折叠。

### 改进

- **整文件 `#![allow(clippy::…)]` 清理**：移除 8 个文件顶部的 Clippy 禁用属性并修复随之暴露的 42 条告警（`too_many_arguments`、`needless_range_loop`、`ptr_arg`、`if_same_then_else`、`explicit_counter_loop`、`option_map_unit_fn`、`enum_variant_names`、`needless_late_init`）；`dead_code` 类整文件放行暂时保留，后续单独立项处理。
- **硬编码英文本地化**：新增 `common.untitled`、`widgets.code_block.edit/done`、`mermaid.source` 等 i18n 键，替换标题栏/代码块/Mermaid 源码等处的硬编码英文（`en`/`zh_Hans` 同步）。
- **文档死链校验**：新增 `scripts/check_docs_links.py` 并接入 CI，检查 `docs/**/*.md`、README、CONTRIBUTING、CHANGELOG、ROADMAP 中的相对链接；修复 `docs/math-support-plan.md` 中 3 处历史死链。
- **打包声明**：`.deb` 增加 `libxkbcommon-x11-0` 运行时依赖；发布流水线 ARM64 构建环境统一为 `ubuntu-22.04-arm`。
- **依赖刷新与安全审计**：执行 `cargo update` 刷新 `Cargo.lock`（`rustls` 0.23.49、`serde_json` 1.0.158、`url` 2.5.9 等），CI 新增 `cargo audit` 步骤。
- **Clippy 门禁收紧**：CI 与 `Makefile` 的 Clippy 从 `-D clippy::correctness` 提升为 `-D warnings`（保留既有 `-A unknown_lints -A float_literal_f32_fallback`），与 Clippy 基线清零后的状态对齐。
- **Clippy 基线告警清零**：修复全部 388 条 Clippy 输出（去重后 368 处告警，覆盖 100 个源文件与 Cargo.toml），包括 `field_reassign_with_default`、`unnecessary_to_owned`、`needless_borrow`、`collapsible_if`、`unnecessary_map_or`、`manual_strip`、`needless_range_loop`、`derivable_impls`、`if_same_then_else`、`type_complexity` 等；删除 `shaping.rs` 中未使用的 `ShaperData` 缓存与相关函数、`ansi_render::render_lines`、`single_instance::poll`、`terminal::pty::pid`、`TerminalPanelState::toggle`、`HtmlExportOptions::resolved_link_base` 等死代码；`embed-resource` 移入 `[target.'cfg(windows)'.build-dependencies]`。

## [0.9.7] - 2026-12-31

### 修复

- **V 模式公式渲染**：修复 `$...$` / `$$...$$` 在渲染视图中被当作纯文本、直接显示 LaTeX 源码的问题。根因是段落与列表项的 `has_inline_elements` / `has_inline_formatting` 判定遗漏了 `MarkdownNodeType::Math`，公式块因此走了纯文本编辑路径。现新增 `math_block` 显示/编辑控制器：含公式的段落与列表项改用 AST 内联渲染，行内公式按文本基线对齐，块级公式自动换行、居中并按阅读栏宽度缩放；点击公式段落进入编辑时仍显示原始 LaTeX，失焦后恢复公式图片。

### 改进

- **V 模式行距**：渲染视图正文行高由 1.6× 调整为 1.8×（默认 15px 字号下 24px → 27px/行），段落、列表、表格与公式段落统一使用 `RENDERED_LINE_HEIGHT_FACTOR`；R（源码）模式继续使用 1.6× 的 `RAW_LINE_HEIGHT_FACTOR`，不受影响。

### 测试

- 新增公式 AST 判定测试（行内/块级 Math 节点识别）与 `render_latex` 逻辑尺寸、基线元数据测试。
- `cargo fmt` 与 `cargo check --all-targets` 通过；完整单元测试由 GitHub Actions `test-gate` 执行。

## [0.9.6] - 2026-12-23

### 修复

- **普通模式正文居中**：修复 R（源码）与 V（渲染）模式正文固定靠左的问题。此前 `max_line_width` 只在禅模式下用于居中，普通模式仅限宽不居中（自 v0.2.5 起长期存在；2026-06 的一次居中改动未进入发布分支）。现两种模式都会在视口内水平居中，行号栏、折叠标记与滚动条随正文列同步移动。
- **分屏分隔条**：S（分屏）模式移除中间 8px 深色分隔条，静止时完全透明；仅在鼠标悬停/拖动时显示 1px 细线，拖动调整比例的功能保持不变。

### 改进

- **自适应行宽**：最大行宽新增 `Auto` 选项并设为默认，正文列宽取可用视口的 70%，限制在 720–1200px，宽屏显示器上不再显得过窄；R/V 模式均使用该策略。
- **配置迁移**：加载旧配置时自动把旧默认的固定 720px 迁移为 `Auto`，用户仍可在设置中选择 `Off`、字符预设或自定义像素宽度。

### 测试

- 新增 `MaxLineWidth::Auto` 序列化/反序列化往返测试与宽度解析测试（窄屏 720px 下限、常规视口 70%、宽屏 1200px 上限；固定预设保持原值）。

## [0.9.5] - 2026-12-22

本版本合入基于 `v0.9.2` 的全仓审查与优化整改（Phase 1–4，PR #11），覆盖崩溃止血、安全加固、热路径性能与显存收敛、死代码与打包清理、架构解耦与单元测试补强。

### 安全

- **HTML 导出加固**：图片嵌入改为分层信任根（`link_base_path` > 工作区根目录 > 文档目录），未保存文档拒绝读取 CWD 或绝对路径；执行 `canonicalize` + 路径边界校验 + `File::open().take(10MB+1)` + `image::guess_format()` 位图魔数校验（默认排除 `.svg`）；数学公式渲染迁至 Comrak AST 阶段以杜绝链接属性注入；过滤 `custom_css` 中的 `</style>`；对属性与头部注释进行脱敏转义；`generate_html_fragment` 默认关闭 `unsafe_`
- **单实例 IPC 加固**：主实例生成 256-bit 随机 token（Unix 锁文件权限 `0o600`），接收端限流 `64 KB` / 128 行并校验 token；区分 `InstanceMessage::{Focus, OpenPaths}`，禁止对未知二进制路径静默 `open::that`
- **更新器加固**：配置 10s 超时，仅以白名单校验后的 `tag_name` 直接构造官方发布 URL，丢弃不可信 `release.html_url`
- **终端布局校验**：为 `SavedWorkspace` / `SavedLayout` / `TerminalLayout` 增加 `validate()`（深度 ≤ 8、总终端 ≤ 16、权重正有限、`cwd` 边界检查），并在全部反序列化入口强制执行；统一布局文件为 `.mdoxide/terminal-layout.json`
- **PDF 导出链接白名单**：拦截 `javascript:` / `file:` / `data:` / `vbscript:` 等非法 URL scheme（含大小写与前导空白变体）

### 修复

- **UTF-8 与索引崩溃清零**：修复 `snippets.rs`、`editor/stats.rs`、`ui/productivity_panel.rs`、`ui/dialogs.rs`、`markdown/parser.rs`、`markdown/formatting.rs`、`markdown/editor/source_patch.rs`、`flowchart/parser.rs` 等字节/字符索引混用与越界切片；在 `string_utils.rs` 统一 `line_col_to_byte_offset` / `char_to_byte_index` / `byte_to_char_index`
- **Mermaid 与 Vim / IME / 视图边界**：为流程图/子图/甘特图/饼图补齐环检测与上下限钳制（含自嵌套子图与 `Kahn` 队列守卫）；Vim 增加 `MAX_VIM_COUNT = 10_000` 饱和限制、修复 `V+k` 锚点与 CRLF/Grapheme 边界；修复折行高度缓存下溢、IME 失焦复位与折行光标定位；Wikilink 目录遍历增加深度 ≤ 16 与符号链接环路守卫
- **设置入口、保存恢复与外部变更**：统一设置快捷键与命令面板至 `open_settings_tab()`；仅在实际关闭标签时清理状态与自动保存文件（`PendingAction::CloseTab(tab_id)`）；watcher 命中 `matches_disk_baseline` 屏蔽自写冲突；「不保存退出」先停 `RecoveryWriter` 再清理恢复快照，避免重启复活；`RecoveryWriter` 先写正文再原子提交元数据并通过 `ack_rx` 回传确认
- **i18n 与 NSIS 安装包**：修复 `locales/{en,zh_Hans,ja,es}.yaml` 错位与占位符问题并新增 `scripts/check_i18n.py`；Windows NSIS 移除顶层 `InstallDirRegKey`，在 `.onInit` 按 64 位优先 + 32 位 `WOW6432Node` fallback 读取旧自定义路径并清理旧 `current` 快捷方式与双卸载项，内置 `FileOpen` 运行占锁检测与双引号卸载元信息
- **PDF 渲染细节**：修复行首禁则折行后宽度重置、空表除零、边距钳制、孤儿列表标号与长代码行软折行

### 性能与内存

- **Raw 与 WYSIWYG 热路径优化**：流式零分配大小写无关搜索（兼容 Full Case Folding）、可视搜索匹配二分过滤、局部脏行与 `LineCache` 复用 `Galley::cursor_from_pos`、连续输入合并与 32 MB 撤销预算、Raw Undo/Redo 直接回放 `Rope` 并同步版本、统一 Toast 时钟并取消深空闲空转；Rendered 模式改用修订号与惰性行偏移缓存
- **有界缓存与零泄漏**：内嵌图片改后台解码 + 128 MB LRU + 路径解析缓存；代码块高亮 128 项 LRU；ANSI 输出按修订号缓存与 `show_rows`；数学公式 256 上限与负缓存；PDF 查看器后台复用 `Arc<Pdf>` 与当前页 ±2 缓存；11 种 Mermaid 图接入 `Arc` 缓存；`RenderedTabRuntime` 按 `tab_id` 精确隔离与回收
- **字体引擎止漏与零拷贝**：`src/fonts/` 彻底移除 4 处生产 `Box::leak` 改用 `Arc<FontData>` 缓存，统一字体优先级并懒加载 `SourceHanSansSC-Bold`；`shaping.rs` 缓存 HarfRust `ShaperData`；`export/pdf/fonts.rs` 改用 `Font::new(bytes.into(), 0)` 零拷贝
- **后台 I/O 与子进程治理**：工作区搜索后台化（可取消 + 2 MB 限流）；`ui/pipeline.rs` 双线程防死锁；`code_execution.rs` 全局并发上限 4 与 200 ms 宽限杀树；终端行级 `LayoutJob` 合并、取消空闲 60 fps 重绘并移除 `powershell.exe` WMI 轮询

### 架构、构建与发布

- **`Document` 写边界收口**：彻底移除 `impl DerefMut for Tab`，全仓所有修改全部迁至 `Tab` 显式事务方法并补充只读视图接口
- **巨型文件模块化拆分**（保持 `pub use` 对外路径 100% 兼容）：拆分 `state`（5 模块）、`markdown/editor`（8 模块）、`markdown/widgets`（6 模块）、`editor/mdoxide`（拆出 `editing`/`formatting`/`ime`/`syntax`/`rendering/scrollbar`）、`fonts`（5 模块）、`app/central`（7 模块）、`config/settings`（3 模块）、`ui/settings`（7 模块）
- **死代码与资产清理**：删除 `status_bar.rs`、`video_embed.rs`、`ast_ops.rs`、6 个 `*_with_structural_keys` 副本、未接入 `widgets` 编辑组件、旧 `BlockMapping`、`export/options.rs` 废弃结构、`export_to_html_file`、`TitleBarButton::show_auto_save`；`toc.rs` 统一复用 `github_heading_slug`；删除 5 个空壳语言文件（`cs`/`ru`/`et`/`nb_NO`/`pt`）与 75 个真死键；删除冗余 `assets/icons/linux/dev.mdoxide.app.desktop`；DEB/RPM 补充打包 `dev.mdoxide.app.metainfo.xml`；删除废弃 `[package.metadata.wix]`
- **构建与 CI/CD 加固**：`build.rs` 增加 `#[cfg(windows)]` + `CARGO_CFG_TARGET_OS` 双重守卫；Linux 构建脚本与 `release.yml` 启用 `CARGO_PROFILE_RELEASE_STRIP=symbols`；`Makefile` 补全 `.PHONY` 与 `fmt-check`；`ci.yml` 新增最小权限、`Swatinem/rust-cache`、`quality`（`fmt`/`i18n`/`clippy::correctness`）与 `msrv`（1.92）门禁；`release.yml` 收紧权限、新增 `test-gate` 并显式断言 DEB/RPM 产物各为 2 个

### 测试

- 将 3 个 `walkthrough_*` `#[ignore]` 导出测试改用 `tempfile::tempdir()` 转正为自动化回归测试
- 在事务 API、Wikilink 深度/symlink 环、Vim 饱和与反向选区、高亮零宽/二分过滤、Mermaid 环图与非 ASCII 样式、SVG/HTML/PDF 安全导出、单实例 token、更新白名单、终端布局边界补齐 30+ 项确定性单元测试
- GitHub Actions 双平台 CI（Run #50975034193）全部 4 个 Job 通过：`Quality & Lint`、`MSRV Check (1.92)`、`Test (Linux)`（1782 通过 / 0 失败 / 2 忽略）、`Test (Windows)`（1783 通过 / 0 失败 / 2 忽略）

## [0.9.2] - 2026-12-20

### 修复

- 同步上游 Ferrite `0.3.2-experimental` #207：新增 `files/safe_write.rs`，保存改为临时文件 + fsync + 替换；Windows 已有文件使用 `ReplaceFileW` 保留 ACL/属性/备用数据流，遇到共享冲突短暂重试；替换失败且目标已不存在时保留并回填临时文件；`atomic::write_atomic` 保持原 API 并委托新实现
- 工作区文件监听忽略 `.mdoxide-save-*.tmp` 保存临时文件，避免保存触发目录刷新
- 移植上游 #193 回归测试：列表项内 4 空格缩进代码块应作为列表项子块保留
- 修复 Linux CI 偶发 `exit code 137`：`kill_child_tree` 不再调用外部 `kill` 命令（Ubuntu procps-ng 对 `-KILL -<pid>` 解析不一致，并可能误杀调用方进程组），改用 libc `kill(2)` 直接向子进程组发送 SIGKILL，并忽略 `0`/`1`/越界 pid；新增无效 pid 与后代终止回归测试

### 构建

- 依赖清理第一阶段：移除未使用的 `krilla-svg` 与 `poll-promise`（`async-workers` 仅保留 `tokio`）；`comrak` 关闭默认特性（`cli`/`syntect`）；新增 `src/util/oklch.rs` 替换 `palette` 的 OKLCH→sRGB 彩虹列色计算，并以 24 色快照测试约束每通道误差 ≤ 1

## [0.9.1] - 2026-12-15

### 修复

- 测试配置目录隔离：`get_config_dir()` 在测试构建下返回每进程独立临时目录（`mdoxide-test-config-<pid>`），运行 `cargo test` 不再通过 `open_file_with_focus()` / `save_config_silent()` 覆盖真实的 `~/.config/mdoxide/config.json`
- 配置保存保护：`save_config()` 在序列化结果与现有 `config.json` 完全一致时跳过写盘，避免重复保存把 `config.json.bak` 覆盖成相同内容，保留最后一个有效旧版本

### 测试

- 新增配置目录隔离断言与“相同内容保存不覆盖备份”回归测试
- 完整测试：1702 通过 / 0 失败 / 6 忽略；测试前后真实用户 `config.json` 与 `session.json` 的 MD5 校验保持一致

### 说明

- 0.9.0 用户反馈的设置丢失源于本地运行测试时的配置写入，不是 0.9.0 运行时配置迁移缺陷；0.9.1 修复根因

## [0.9.0] - 2026-12-15

### 修复

- 保存守卫：图片/PDF 预览标签与加载中/加载失败的占位标签拒绝写入，写入层与界面入口统一检查 `Document + Ready`，避免以空内容覆盖原文件
- 保存冲突：写入前核对打开/上次保存时的磁盘字节基线；外部修改后保存会弹窗提供「与磁盘版本比较 / 另存为 / 覆盖 / 取消」，批量保存遇冲突不静默覆盖
- 符号链接：Unix 原子写入沿符号链接解析真实目标，保存后保留链接并更新目标文件
- 查找替换：匹配结果绑定标签 ID 与正文修订号，切换标签或正文版本变化后自动失效/重算；替换统一在 Tab 正文上执行并走编辑事务，单次与全部替换均进入撤销/重做；过期范围与多字节字符边界不会再触发切片 panic
- 工作区搜索：区分大小写的字面搜索改为字符边界推进（非重叠语义），中文/emoji 等首字符为多字节时不再退出进程
- 编码切换：重新解码替换正文时重置撤销/重做历史与待提交快照；仅更改保存编码保留历史
- HTML 导出：默认配置下数学公式与 Mermaid 通过受信任占位符回填，不再被裸 HTML 过滤吞掉，同时继续过滤用户裸 HTML；本地图片路径先做百分号解码再读取，中文与空格文件名可正确嵌入为 data URI
- PDF 导出：长代码块按页剩余高度逐页拆分背景与文本行，末尾行不再落到页面之外；短代码块不额外分页
- 代码执行：超时与停止覆盖输出回收阶段，主循环不再阻塞等待管道线程，直接子进程退出但后代仍持有写端时仍按期限返回
- 终端：PTY 输出改为 4 MiB 有界缓冲并施加背压；输出消费移至每帧更新路径，隐藏面板或禅模式下仍持续消费，不再无界积压
- 单实例：使用每用户 OS 独占锁与端口元数据分离，并发启动只有一个主实例；退出仅由锁持有者清理自身记录
- 退出恢复：仅当恢复正文与 `session.json` 元数据全部写入成功后才删除崩溃恢复快照

### 构建与发布

- 发布工作流新增 `version-check`：tag 与 `Cargo.toml` 版本不一致时失败；发布前校验 DEB/RPM 版本及 Windows 安装包文件名
- Windows NSIS 安装包记住自定义安装目录（`InstallLocation`，并兼容旧版 `UninstallString`），升级清理旧目录，x64/ARM64 卸载登记保持独立；`VERSION` 改为必填
- Linux 本地打包脚本前置检查 `cargo-deb` / `cargo-generate-rpm`，清理旧产物并在干净暂存目录核验本次 DEB/RPM 版本后才更新 `dist/`

### 测试

- 新增保存守卫、磁盘冲突与强制覆盖、批量保存冲突、编码切换重置历史、替换撤销事务、英文/中文/emoji 搜索边界、符号链接写入、HTML 公式/Mermaid/裸 HTML 过滤、中文与空格图片嵌入、PDF 代码块分页、代码执行硬期限、单实例文件锁等回归测试

## [0.8.7] - 2026-12-12

### 修复

- 更新检查：识别四段热修复版本（`v0.8.6.1` 判为比 `0.8.6` 新），缺失段按 0 比较；`-hotfix.N` / `-beta.N` 后缀仍忽略；空段（`0.8.6.`）、非数字段与多余段（`0.8.6.1.2`）按无效版本处理（对应上游 PR #220）

## [0.8.6] - 2026-11-30

### 修复

- 换行行的上/下移动改用渲染器报告的真实行断点（`WrapInfo.row_starts`），短换行行不再漂移光标列；渲染器尚未报告断点时回退原估算
- 表格换行单元格的行高计入字形墨迹溢出（`mesh_bounds`），中文与斜体字形不再被下一行覆盖

## [0.8.5] - 2026-11-28

### 新增

- MarkText 特性移植：
  - 脚注渲染：正文按首次引用顺序显示编号，文末定义显示 `[n]` 标签与缩进内容
  - 表格棋盘插入：格式菜单「插入表格」弹出 6×8 悬浮网格，选择行列后插入 GFM 表格骨架
  - 标题折叠：渲染视图标题左侧 chevron 折叠章节（支持嵌套）；View 菜单提供「折叠全部标题 / 展开全部标题」
  - Slash 快速插入：渲染段落输入 `/` 或 `、` 弹出块类型候选（标题 1–3、无序/有序/任务列表、引用、代码块、表格、公式块、Mermaid、分隔线），↑/↓ 选择，Enter 或点击应用
  - Emoji 补全：渲染段落输入 `:prefix` 弹出 emoji 短代码列表，选择后插入 `:name:`
- 渲染视图支持上标与描述列表节点（解析扩展默认关闭，与 MarkText 的默认偏好一致）
- 渲染右键菜单新增「复制为 HTML」；图片悬停工具支持复制路径与打开所在文件夹
- 设置搜索纳入键盘快捷键：输入命令名或组合键即可看到当前绑定
- 链接弹窗新增「取消链接」：保留显示文本并剥离 `[text](url)` / 裸链接语法
- 图片缩放：渲染视图图片右下角拖拽手柄调整宽度，写回为 `<img src alt width>`；手写的 `<img width="N">` 直接按指定宽度渲染
- 标题锚点：渲染视图标题左侧 `#` 按钮复制 GitHub 风格标题链接

## [0.8.1] - 2026-11-25

### 新增

- UI 缩放持久化：`Ctrl+=` / `Ctrl+-` / `Ctrl+0` 与 `Ctrl+滚轮` 调整的整体缩放保存到设置，重启后自动恢复（范围 0.2–5.0，配置中的非法值重置为 100%）

### 变更

- 清理全部编译告警（33 → 0）：移除 MarkText 化重构后遗留的未使用代码（状态栏专用 LSP 文本、标题栏 logo 纹理加载、侧栏切换条、`TextStats::format_compact` 等），迁移废弃的 egui 0.34 API（`egui_wants_keyboard_input`、`scroll_source`、测试中的 `run_ui`/`show_inside`）

## [0.8.0] - 2026-11-17

### 新增

- Markdown 渲染：支持 `<details>/<summary>` 折叠块、`<div align>` 对齐容器，以及 `<kbd>/<sup>/<sub>/<img>` 内联标签与 `<br>` 换行
- Mermaid：图表点击后打开缩放/平移弹窗；支持 `sequenceDiagram autonumber`、`%% @pos` 手动布局、`fa:` 前缀剔除、`linkStyle` 多索引与 fit-to-pane
- Mermaid gitGraph：commit `tag`/`type`、branch `order`、`cherry-pick`、LR/TB 布局与 tag 徽章
- 编辑器：Tab/Shift+Tab 行缩进、Alt+Z 自动换行、Ctrl+Shift+R 从磁盘重载、连续输入合并撤销
- 渲染视图：方向键块导航（标题/段落）、Enter 进入编辑、预览锁定、Frontmatter 属性卡片、渲染/分屏查找滚动
- 字体：渲染视图与编辑器可各选独立字体（含自定义系统字体）；终端字体选择与 Nerd Font/Powerline 字形回退
- 设置：设置搜索按逐行过滤并直接显示匹配控件；Stats 页新增运行时模块（字体、Mermaid 缓存、终端会话）
- 文件：本地链接/图片相对路径解析；二进制/不支持文件交给系统默认应用并提示；剪贴板图片粘贴到 `assets/`
- Linux：中键主选区粘贴（150ms 防抖，单次撤销步骤）；可选原生系统标题栏（需重启）
- 标签栏右键菜单；文件树活动行高亮、目录图标着色与缩进引导线

### 修复

- 脏标签切换编码先确认，避免未保存修改丢失
- 有损编码保存拒绝写盘并提示改用 UTF-8，不再写入 `&#NNNN;`
- UTF-16 BOM 在二进制判定前识别；二进制检测不再误判 UTF-16 文件
- CRLF/混合行尾保持：Enter/Backspace/Delete、行操作、TOC 与渲染提交按文档主导行尾写入
- Mermaid 半输入括号不再因反向切片崩溃；引用块/嵌套列表编辑保留容器前缀
- 退出/关闭窗口保存全部修改标签；Don't Save 清理恢复与自动保存文件
- 配置损坏时保留 `config.json.corrupt-*`，避免被下一次保存覆盖
- Unicode 大小写不敏感搜索（`İstanbul` 可匹配 `istanbul`，`ß` 不匹配 `ss`）

### 构建

- `rfd` 升级到 0.17，修复最新 stable 下 `ashpd 0.8` 编译失败

### 说明

- `Document.content` 仍为 `String`，Raw 编辑器 `TextBuffer` 的 Rope 尚未合并为唯一正文
- 预览仍按块选择；跨段拖选通过“复制全部”覆盖

## [0.6.5] - 2026-11-10

### 变更

- 正文所有权收敛（P1-01 第二步）：新增 `Document`，统一持有正文、原正文、路径、编码/BOM/原字节、撤销历史、修订号与修订缓存；`Tab` 移除 `content`/`path`/`content_version` 等字段，通过 `Deref`/`DerefMut` 转发到 `document`
- 标签构造与会话恢复路径统一构造 `Document`，补齐 `had_bom`/`original_bytes` 初始化
- `state.rs` 按领域拆分（P1-04 第一次拆分）：`state/document.rs`、`state/editor_session.rs`、`state/ui_state.rs`、`state/workspace.rs`；`state.rs` 从 8246 行降至 4841 行
- 清理 `Tab` 结构体尾部的悬空文档注释（该注释会触发 `E0585` 并把结构体恢复为错误类型）

### 说明

- 本版为内部架构版本，无用户可见功能变更
- `Document.content` 仍为 `String`，Raw 编辑器 `TextBuffer` 的 Rope 尚未合并；跨模块正文写入尚未收敛到统一文档 API

## [0.6.0] - 2026-11-09

### 变更

- Rust 工具链切换为 stable（`rust-toolchain.toml` 不再固定 1.92；CI/Release 使用 `dtolnay/rust-toolchain@stable`）
- 会话、逐标签恢复与自动保存统一使用 `write_atomic`：临时文件 + fsync + rename + 目录 fsync + 唯一临时名
- 配置保存保留真正的上一版：先写 `config.json.bak`，再原子替换 `config.json`
- 崩溃恢复改为单写后台线程；UI 线程只提交快照，干净标签内容哈希按修订号缓存
- 工作区索引增加 400 ms 静默期与 `worker_active` 限制，同一时刻最多一个扫描线程

### 性能

- Raw 编辑器改为操作级上报：`TextBuffer` 记录 insert/delete，`EditorWidget` 重放到 `Tab.content`；不再每键整篇 `to_string` + 全文 diff
- Raw 不再每帧准备撤销快照

### 说明

- P1-01 第二步（`Document`/`EditorSession` 单一 Rope、移除 `Tab.content` 第二副本）留待后续版本
- 预览跨段选择仍不支持；右键“复制全部 / 复制为 Markdown”可覆盖整篇复制

## [0.5.1] - 2026-10-31

### 新增

- 源码编辑器（Raw）右键菜单：复制、剪切、粘贴、全选，支持多光标选区
- 预览（Rendered）块级右键菜单：可编辑块支持复制/剪切/粘贴/全选，绘制块支持“复制本段”
- 预览右键菜单新增“复制全部（纯文本）”与“复制为 Markdown”，用于整篇复制
- 中英文翻译键增至 1006

### 说明

- 预览仍按块渲染与编辑，跨段拖选暂不支持；“复制全部”覆盖整篇复制需求
- 纯文本投影仅在点击菜单时计算，不重新引入每帧全文扫描

## [0.5.0] - 2026-10-24

本版完成 0.4/0.5 的架构不变量落地：正文修订号统一驱动编辑器与缓存，外部修改只有一个入口，启动恢复只有一个协调路径，并把每帧工作量从文档长度上解耦。

### 新增

- 文档修订号（`content_version`）成为编辑器同步、撤销快照、AST/Mermaid/小地图缓存的唯一失效依据
- `Tab::replace_from_disk`：外部修改统一更新正文、编码/BOM、磁盘锚点与修订号；未保存时保留本地编辑并提示
- `DocumentSizePolicy`：1 MB / 5 MB / 10 MB 阈值集中到 `src/config/size_policy.rs`
- 版本化 AST 缓存：按文档 ID + 修订号命中，滚动/移光标不再哈希全文
- 工作区索引支持取消令牌，切换工作区或重建时终止旧遍历
- 代码执行输出上限 2 MB；Unix 独立进程组、超时终止整个进程树；临时脚本使用 `create_new` + 0600
- HTML 导出新增“允许活动内容”选项（默认关闭，不再把不可信 Markdown 的脚本写入导出文件）

### 变更

- 启动恢复只保留 session.json 一条路径；构建恢复结果失败时保留现有标签，不再先清空
- 配置只加载一次（`MDOxideApp` 接收 `main` 已加载的 `Settings`）
- 崩溃恢复按标签修订号增量写入，未变化文档不再每 5 秒重写全文
- 关闭标签只移除该文档的 AST 缓存，不再清空其他文档缓存；AST 缓存增加 64 MB 字节预算
- 终端布局默认不再随工作区自动加载（可在设置中开启）
- 撤销快照由“每帧全文哈希”改为“修订号变化时准备”，Raw 编辑同步不再依赖长度或大文件猜测

### 修复

- 大于 5 MB 且长度不变的外部修改会被 Raw 编辑器忽略，随后用旧缓冲覆盖磁盘内容
- 外部修改使用 UTF-8 有损解码导致非 UTF-8 文档损坏
- 会话恢复全部失败时窗口变空
- 行/删除/移动行操作未推进内容修订号，导致撤销缓存与编辑器同步失效

## [0.3.2] - 2026-10-24

### 新增

- Linux 与 Windows 发布产物增加 ARM64 架构：RPM aarch64、DEB arm64、Windows ARM64 安装包；每个平台同时提供 x86_64 / x64 版本
- 标题栏恢复专注模式（Zen）切换按钮，与 F11 和菜单项共用状态

### 修复

- 标题栏视图切换与字数统计重叠：`ViewModeSegment` 不再为每个分段二次分配布局空间，避免 RTL 布局中光标反向推进
- ARM64 Windows 安装包与 x64 安装包可并存（独立安装目录、开始菜单与卸载注册表项）

## [0.3.1] - 2026-10-24

### 变更

- 标题栏恢复 Ferrite 快捷控件：视图模式分段切换（源码 / 分屏 / 渲染）与设置按钮，同时保留 MarkText 汉堡菜单和居中标题
- 标题栏右侧重排为：文档统计 → 视图切换 → 设置 → 最小化 / 最大化 / 关闭；右侧区域由 190px 扩至 300px
- 禅模式（F11）保留顶部标签页，只隐藏侧栏与状态栏，写作时仍可切换文档

## [0.3.0] - 2026-10-24

### 变更

- 界面按 MarkText 复刻：32px 无边框标题栏 + 汉堡应用菜单（文件 / 编辑 / 格式 / 视图 / 工具 / 帮助），居中显示目录、文件名与未保存圆点，右侧显示文档统计与窗口按钮
- 移除 Ferrite 遗留元素：ribbon 工具栏、底部状态栏、右侧侧栏开关条；通知改为底部居中浮动 toast
- 标签栏改为 MarkText 样式：28px 高、活动标签主题色下划线、未保存圆点与悬停关闭按钮共用位置、长标题省略
- 正文行距 1.5 → 1.6（15px 字号对应 24px 行高），块高度估算同步
- 中文文档在标题栏显示字符数，英文文档显示词数
- 翻译键由 989 增至 996，新增菜单与视图项本地化

### 修复

- 表格文字被裁剪：列宽 / 行高测量与绘制统一使用同一富文本布局；价格、URL 等不可断词允许任意断行；列宽总和超限时等比缩放
- 表格行高不足：按 1.6 倍行距的富文本实际高度计算，并增加 2px 余量
- 表格单元格内边距增大（横向 10px、纵向 8px）
- CI 测试：行高相关断言改用 `FIXED_LINE_HEIGHT`；主题循环测试覆盖 Duskfox Blurred

## [0.2.0] - 2026-10-24

### 新增

- Duskfox Blurred 主题：色号读取自 Zed 的 `nvim-nightfox` 扩展（`Duskfox - blurred`），半透明表面并支持窗口透明
- 重新设计应用图标：duskfox 配色、透明圆角，覆盖 16–1024 PNG 与 Windows 多尺寸 ICO
- GitHub Pages 项目主页与竖版项目海报（海报仅标注 `wenyinos/mdoxide`）
- Release 发布页模板与 `checksums.txt`：由 release workflow 汇总 Linux/Windows 产物后统一发布

### 变更

- 界面汉化补全：中英文 989 个翻译键完全对齐，命令名、命令分类、设置项、错误提示全部本地化
- 启动语言默认跟随系统区域设置，用户显式选择后固定
- 默认字号 15px、1.5 倍行高；中文界面优先思源黑体

### 修复

- Windows NSIS 安装包：相对路径按脚本目录解析、版本号去除 `v` 前缀
- 界面残余英文：ribbon、视图切换、反向链接、状态栏、PDF/图片错误提示等

## [0.1.2] - 2026-10-24

### 新增

- 界面汉化补全：新增 90 余个中文翻译键，覆盖命令面板、设置面板、导出对话框、错误提示、欢迎页、frontmatter 面板等模块
- 启动语言默认跟随系统区域设置；用户在设置中显式选择语言后才固定该选择
- 界面与编辑器默认字号由 14px 提升到 15px，中文界面优先使用思源黑体，改善小字号下的可读性

### 修复

- Windows 安装包构建失败：release workflow 现在安装 NSIS 并从 tag 解析版本号
- 界面残留英文文案：命令面板分类、frontmatter 面板、欢迎页、语言服务器设置、PDF 预览错误等

## [0.1.0] - 2026-10-24

首个开发版本，基于上游 v0.3.0（commit `3ba085c`）。

### 新增

- 保存原子化：`files::atomic::write_atomic`（临时文件 → fsync → 原子替换，保留权限），Save / Save As 全部接入
- 数学公式导出：HTML 与 PDF 均通过 RaTeX 渲染为内联 PNG；HTML 暗色主题自动反色
- PDF 导出嵌入思源黑体，中文不再缺字
- 手动导出走查测试（`cargo test --bin mdoxide walkthrough -- --ignored`）

### 变更

- 项目更名为 MDOxide（原上游项目），crate、应用 ID、配置目录、环境变量、桌面文件同步更新
- Markdown AST 缓存改为 `Arc<MarkdownDocument>`，缓存命中不再深拷贝
- CI 改为 push 到 master、PR、手动触发三种方式

### 移除

- Git 集成（`src/vcs`、`git2` 依赖、文件树状态徽章、状态栏分支指示、自动刷新）
- Nix 支持（`flake.nix`、`flake.lock`、Nix 工作流与相关文档）
- 上游遗留文档与产物：`.planning/`、`docs/ai-workflow/`、`portable/`、`wix/`、`.signpath/`、上游截图与品牌图、84MB 测试 CSV
- `release.yml`（上游专属签名/打包配置），M5 阶段重建

### 修复

- 会话恢复：无身份恢复文件不得覆盖有路径的标签（数据丢失缺陷）
- 上游 42 个测试编译错误（`TextBuffer` 导入、Mermaid 测试路径、图标常量、`expand_rect` 导入、`Task::to_markdown` 缺失）
- PDF 导出：表格边框误填充为深色（绘制状态泄漏）、中文长段落不换行且溢出右边距、行首标点、行内公式撑破行高、链接颜色被正文色覆盖、任务列表标记缺字
