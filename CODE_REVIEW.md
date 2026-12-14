# MDOxide v0.8.7 代码审查报告

**结论：17 项发现（4 项 P1、12 项 P2、1 项 P3）。建议先修保存与替换的数据完整性问题，再修工作区搜索崩溃。** 预览模式的保存问题修复前，请不要在图片、PDF 或尚未加载完成的标签中按保存快捷键。

基线：`master` / `a1b09fe`，审查开始时工作树干净。5 个子智能体并行检查编辑器、文件与会话持久化、渲染与导出、运行时与终端、CI 与发布；主审复核相关调用链并运行现有检查。以下发现基于静态证据，未逐项做界面复现。P1 为常规操作可导致原始数据丢失或进程退出；P2 为特定条件下的功能、可靠性或输出错误；P3 为开发工具反馈问题。

> **复审核实（2026-12-15，基线 HEAD `a1b09fe`）**：逐项对照源码核实，17 项均成立；其中 **P2-6 需限定触发入口**（CLI 打开走 `canonicalize`，原生对话框、拖放、文件树/搜索/反向链接等入口不会），**P1-2 补充两项细节**（`central_panel.rs:821` 在旧范围落入多字节字符内部时会 panic；未创建过 Raw 编辑器时替换命令会静默无效）。每项末尾附「复审核实」与「整改方式（含回归）」；本次复审未修改源码，只更新本文件。

## P1｜优先修复

1. **在图片、PDF 或未加载标签保存，可能把原文件替换为空文件。** [保存快捷键](</home/zemi/MyDev/mdoxide/src/app/keyboard.rs#L229-L231>)进入[只拦截特殊标签的保存处理](</home/zemi/MyDev/mdoxide/src/app/file_ops.rs#L343-L373>)；[图片标签](</home/zemi/MyDev/mdoxide/src/state.rs#L773-L775>)、[PDF 标签](</home/zemi/MyDev/mdoxide/src/state.rs#L821-L823>)与[加载占位](</home/zemi/MyDev/mdoxide/src/state/document.rs#L954-L965>)持有原路径，却没有可保存的正文。[普通保存](</home/zemi/MyDev/mdoxide/src/state.rs#L1178-L1202>)和[另存为](</home/zemi/MyDev/mdoxide/src/state.rs#L1252-L1268>)均未校验标签类型或加载状态。**建议：**在写入层共用 `Document + Ready` 守卫，界面同步禁用；回归覆盖预览、加载中、加载失败均拒绝写入，原字节不变且普通文档仍能保存。

   - **复审核实：成立。** `handle_save_file` 仅拦截 `is_special()`（`file_ops.rs:343-373`），`handle_save_as_file`（`file_ops.rs:419`）没有标签类型检查；`save_active_tab` / `save_active_tab_as`（`state.rs:1178-1278`）只要求 `path.is_some()` 并直接 `encode_content()`（`document.rs:1488`），而图片/PDF 标签（`state.rs:773-785`、`821-833`）与 Loading 占位（`document.rs:954-965`）的 `content` 为空；加载失败由 `fail_loading`（`document.rs:1029-1032`）只把 `tab_content` 改为 `Error`，路径仍在。结果是以 0 字节覆盖原文件并执行 `mark_saved()`。`save_all_modified_path_tabs`（`state.rs:1214-1239`）也未按标签类型/加载状态过滤。
   - **整改方式：**
     1. 在 `Tab` 上定义统一可写判定（例如 `can_save(&self) -> bool`）：`matches!(self.kind, TabKind::Document) && matches!(self.tab_content, TabContent::Ready)`。
     2. 在写入层 `save_active_tab`、`save_active_tab_as` 入口首先校验 `can_save()`，失败返回明确错误（不调用 `encode_content`/`write_atomic`，不改 `original_bytes`、不 `mark_saved`）；`save_all_modified_path_tabs` 的候选过滤同时要求 `can_save()`。
     3. 界面层 `handle_save_file` / `handle_save_as_file` 在调用前按同一条件早退，保存快捷键、菜单/工具栏保存项按 `can_save()` 禁用（预览类标签不出现可用的保存动作）。
     4. 回归：对 `ImageViewer`、`PdfViewer`、`Loading`、`Error` 四种标签分别调用保存与另存为，断言拒绝且原文件字节完全不变；`Document + Ready` 仍能正常保存；批量保存跳过上述标签。

2. **切换标签或编辑模式后，查找替换可能改写错误内容。** [标签切换](</home/zemi/MyDev/mdoxide/src/state.rs#L1024-L1040>)不清理全局匹配；[编辑面板](</home/zemi/MyDev/mdoxide/src/app/central_panel.rs#L801-L829>)继续传递旧字节范围，且导航只限制长度，不校验 UTF-8 边界。[批量替换](</home/zemi/MyDev/mdoxide/src/editor/mdoxide/find_replace.rs#L134-L158>)不核验原文；[替换命令](</home/zemi/MyDev/mdoxide/src/app/find_replace.rs#L172-L205>)也能在 [Raw 缓冲区下一次同步](</home/zemi/MyDev/mdoxide/src/editor/widget.rs#L502-L540>)前，把旧正文整份写回，覆盖渲染模式下的编辑。**建议：**结果绑定标签 ID、正文版本和查询选项，替换时以当前正文验证或重算。回归覆盖切换到无匹配标签、跨模式编辑，以及过期范围不会让 Unicode 导航崩溃。

   - **复审核实：成立，并补充两点。**
     - `FindState`（`editor/find_replace.rs:32-55`）不携带标签 ID、`content_version` 或查询选项快照；`set_active_tab`（`state.rs:1027-1040`）只改索引和 `needs_focus`，全仓库仅 `cleanup_tab_state`（`app/mod.rs:969`，关闭标签时）调用 `find_state.clear()`。因此切换标签后 `find_state.matches` 仍是旧标签的字节范围；`central_panel.rs:801-832` 直接把这些范围传给高亮和 `scroll_to_match`。
     - 确定的 Unicode 崩溃点：`central_panel.rs:821-823` 执行 `let start = (*start).min(tab.content.len()); tab.content[..start].matches('\n').count()`，若旧 match 起点落在新标签多字节字符内部，字符串切片 panic（release `panic = "abort"` 直接退出）。编辑器内高亮/滚动使用 `try_byte_to_char().unwrap_or(...)` 与 `try_byte_to_line().unwrap_or_else(...)`（`highlights.rs:85-108`、`410-416`；`editor.rs:2064-2071`）不会退出，但会标错位置。
     - 替换路径 `handle_replace_current` / `handle_replace_all`（`app/find_replace.rs:130-222`）通过 `get_mdoxide_editor_mut` 操作 `MDOxideEditorStorage` 缓存：若该标签曾在 Raw/Split 模式下创建过编辑器，切到 Rendered 后渲染编辑只修改 `tab.content`，缓存编辑器仍保留旧正文，替换后 `editor.buffer().to_string()` 整份写回 `tab.content`（`find_replace.rs:147-155`、`194-202`），覆盖渲染编辑；若从未创建过编辑器（一直 Rendered 模式），`get_mdoxide_editor_mut` 返回 `None`，`unwrap_or(false)` 使替换静默无效果。`MDOxideEditor::replace_current_match` 用缓存 `search_matches` 的字节范围直接改 rope（`editor/mdoxide/find_replace.rs:34-108`），不校验当前正文。
   - **整改方式：**
     1. 让查找结果带身份签名：`FindState` 记录 `tab_id: Option<usize>`、`content_version: u64`、查询参数快照（`search_term`、`case_sensitive`、`whole_word`、`use_regex`），`find_matches` 时写入；提供 `matches_valid_for(tab)` 校验。`set_active_tab`、`replace_from_disk`、`undo`/`redo`、`set_encoding`、关闭标签时调用 `clear()` 或在下次使用前依据签名失效。
     2. `central_panel` 使用 matches 前校验签名，不匹配则基于当前 `tab.content` 重新 `find_matches`；`tab.content[..start]` 改为按字符边界安全计算（`char_indices().take_while(|(i, _)| *i < start).count()`，或先将 `start` 向下取到 `is_char_boundary` 边界）。
     3. 替换统一以 Tab 的 `content` 为唯一真源：不读取可能过期的缓存编辑器正文；在 `tab.content` 上按当前 `FindState` 重算或校验范围（验证范围文本等于搜索词）后执行替换，通过统一编辑事务写回（见第 7 项），并同步/失效 `MDOxideEditorStorage` 中该 tab 的缓冲区与版本号；Raw 模式下同样走该路径。
     4. 回归：切换到无匹配/短内容/多字节内容标签后 F3 与高亮不崩溃、不替换错误位置；Raw 编辑后切 Rendered 再编辑再替换保留渲染编辑；旧的范围遇到中文/emoji 导航不 panic。

3. **保存能无确认覆盖另一编辑器已写入的版本。** [文件监听](</home/zemi/MyDev/mdoxide/src/app/file_ops.rs#L1302-L1338>)遇到本地未保存改动只显示短暂提示；[普通和批量保存](</home/zemi/MyDev/mdoxide/src/state.rs#L1178-L1232>)不核对磁盘基线就替换文件。**建议：**不依赖监听通知，在写入前检查打开或最后保存时的磁盘基线；遇冲突允许比较、另存或明确覆盖。回归覆盖有通知、无通知和批量保存三条路径。

   - **复审核实：成立。** 监听回调（`file_ops.rs:1296-1350`）仅在 `tab.is_modified()` 时弹出 `external_change_kept_local` toast，不记录冲突状态；`save_active_tab`（`state.rs:1178-1210`）与 `save_active_tab_as`（`1252-1278`）直接 `write_atomic`，`save_all_modified_path_tabs`（`1214-1239`）逐个调用 `save_active_tab`，三处均不读取磁盘当前内容。基线数据已经存在：`disk_content_hash()`（`document.rs:1123-1131`）返回打开/最后保存时的内容哈希（大文件用 `original_content_hash`，小文件对 `original_content` 现算）。
   - **整改方式：**
     1. 抽出保存前冲突检查 helper，`save_active_tab` / `save_active_tab_as` 共用：目标文件已存在时读取磁盘字节，按与 `disk_content_hash()` 相同的算法计算哈希（保持编码解码路径一致；大文件用同样解码后的内容哈希），与打开/最后保存基线比较。基线缺失（新文件/未记录）时跳过检查。
     2. 基线不一致则返回专用错误（如 `Error::DiskConflict { path }`），**不写入**；`handle_save_file` 捕获后弹出冲突对话框，提供「比较」「另存为」「覆盖」三项；用户明确选择覆盖时以 `force` 参数重新调用写入，只有 `force == true` 才跳过检查。
     3. 批量保存逐个检查，遇冲突跳过该标签并汇总提示，不静默覆盖；未冲突的标签正常保存。
     4. 需要同时调整打开/保存/`replace_from_disk` 时基线维护（现有 `original_content` / `original_content_hash` / `original_bytes` 已随这三处更新，确认 `save_active_tab_as` 到新路径时重置基线即可）。
     5. 回归：外部修改并触发监听通知、外部修改但监听未通知（直接改盘后再保存）、批量保存含冲突标签三条路径，均阻止覆盖；确认覆盖后才写入；原文件内容在取消时保持不变。

4. **工作区区分大小写的字面搜索命中多字节字符时可能退出。** [字面搜索](</home/zemi/MyDev/mdoxide/src/ui/search.rs#L299-L309>)按匹配起点加一个字节继续切片；命中首字符为多字节时，起点落在字符内部，[界面线程触发该搜索](</home/zemi/MyDev/mdoxide/src/app/central_panel.rs#L2813-L2833>)，且[发布配置](</home/zemi/MyDev/mdoxide/Cargo.toml#L149-L153>)使用 `panic = "abort"`。**建议：**只在字符边界推进，并明确重叠匹配语义；回归覆盖中文、表情和 ASCII 重叠匹配。

   - **复审核实：成立。** `ui/search.rs:302-310` 的 `case_sensitive` 分支：
     `while let Some(pos) = line[start..].find(&query) { let abs_pos = start + pos; positions.push((abs_pos, abs_pos + query.len())); start = abs_pos + 1; }`
     当匹配首字符为多字节（如 `query` 为「中」）时 `abs_pos + 1` 位于 UTF-8 字符内部，下一轮 `line[start..]` 立即 panic（`byte index is not a char boundary`）；用户在文件搜索面板触发后运行在界面线程（`central_panel.rs:2813-2833` → `search_panel.search`），release 配置 `panic = "abort"`（`Cargo.toml:152`）导致进程退出。不区分大小写分支走 `string_utils::find_case_insensitive`，不受影响。当前 `+1` 混用了“重叠匹配”推进方式又与 `abs_pos + query.len()` 的记录方式不一致，需明确语义。
   - **整改方式：**
     1. 明确匹配语义并与编辑器内查找保持一致：采用**不重叠**匹配时把循环改为 `start = abs_pos + query.len()`（同时增加 `if start >= line.len() { break; }`）；若确实需要重叠匹配，则改为按字符推进：`let step = line[abs_pos..].chars().next().map(char::len_utf8).unwrap_or(1); start = abs_pos + step;`，并保证 `start` 永远在字符边界。
     2. 记录 `match_end = abs_pos + query.len()`（匹配本身总是完整字符），不做字节中点切片；可在循环条件加 `start <= line.len()`。
     3. 回归测试覆盖：中文查询命中中文行、emoji 查询、混合 ASCII/中文文本、ASCII 重叠（如 `aa` 在 `aaa` 中）按选定语义断言结果且不 panic。

## P2｜可靠性与功能错误

5. **退出时写入新会话失败，仍会删除较新的恢复快照。** [退出处理](</home/zemi/MyDev/mdoxide/src/app/mod.rs#L2795-L2818>)只记录失败、仍清理快照；[启动恢复](</home/zemi/MyDev/mdoxide/src/config/session.rs#L582-L618>)因此可能退回旧会话，找不回仅存在于快照中的未命名标签。**建议：**正文和元数据均提交成功后才清理；回归注入会话写入失败，验证重启仍能恢复便笺。

   - **复审核实：成立。** `on_exit`（`app/mod.rs:2788-2822`）顺序为：`recovery_writer.shutdown()` → 保存 productivity → `state.save_recovery_content()` → `capture_session_state()` → `save_session_state()`（返回 `bool`，失败仅 `warn!`）→ 无条件 `clear_crash_recovery_snapshot_file()` → `remove_lock_file()`。其中 `save_recovery_content()`（`state.rs:1623-1646`）返回 `()`，单个正文写入失败仅 `warn!`，调用方无法感知；`save_session_state` 内部失败返回 `false`（`session.rs:489-563`）。`load_session_state`（`session.rs:582-618`）按 mtime 在 `session.recovery.json` 与 `session.json` 之间选取较新者，因此快照被删后会退回可能更旧、缺少未命名标签元数据的 `session.json`。
   - **整改方式：**
     1. 把 `save_recovery_content` 改为返回 `bool`（或失败计数），收集每个 job 的结果；`on_exit` 中记录 `recovery_ok`。
     2. 仅当 `recovery_ok && save_session_state(&session_state)` 为真时才调用 `clear_crash_recovery_snapshot_file()`；任一失败时保留 crash 恢复快照并输出明确错误日志（可再加一次用户可见提示），避免下次启动丢失新建/未命名标签。
     3. 回归：通过测试钩子或让配置/会话路径不可写来注入 `save_session_state` 失败与 recovery 正文写失败，模拟异常退出后重新 `load_session_state()`，断言仍从 `session.recovery.json` 恢复元数据且 `recovery/<id>.json` 能取回未命名标签正文；全部成功时才删除快照。

6. **在 Unix 上保存通过符号链接打开的文档，会替换链接而非更新目标。** [打开](</home/zemi/MyDev/mdoxide/src/state.rs#L901-L925>)保留传入路径，[写入](</home/zemi/MyDev/mdoxide/src/files/atomic.rs#L14-L37>)将临时文件重命名到链接目录项，目标内容不变。**建议：**明确保存到链接目标或明确拒绝；回归同时验证链接类型和目标字节。

   - **复审核实：成立，但需限定入口。** `write_atomic`（`files/atomic.rs:14-45`）对 `path` 直接 `fs::rename(tmp_path, path)`，会替换符号链接本身；`open_file_with_focus`（`state.rs:857-926`）直接使用传入 path 写入 `tab.path`。不同的是，CLI 启动路径在 `open_initial_paths` 中已 `canonicalize()`（`app/mod.rs:556-570`），因此从 CLI 打开链接会被解析为真实路径；但原生文件对话框（`handle_open_file` → `open_multiple_files_dialog`，`file_ops.rs:33-100`）、拖放（`file_ops.rs:1644` 起）、文件树/工作区搜索/反向链接/wikilink（`open_file` 调用点 `file_ops.rs:1141`、`1885`、`2061`、`app/mod.rs:1722`，均未 canonicalize）等入口保留符号链接路径，保存时会替换链接。
   - **整改方式：**
     1. 明确并实现一种语义（推荐「跟随链接写入目标」）：在写入层（`write_atomic` 或保存 helper）检测目标是否为符号链接；Unix 上通过 `symlink_metadata` + 循环 `read_link`/`canonicalize` 解析真实目标，将临时文件创建在真实目标所在目录并对真实目标 `rename`，保留链接本身；权限读取与目录 fsync 也针对真实目标。`save_active_tab_as` 写入用户新建路径时按普通文件处理。
     2. 若选择「拒绝保存链接」语义，则在打开或保存入口检测符号链接并返回清晰错误/提示另存为，同时测试链接和目标均不变；不要静默替换链接。
     3. 注意 tab 内显示的 `path` 可保持链接路径（便于用户识别/最近文件），磁盘基线检查（第 3 项）与写入均作用于解析后的真实目标。
     4. 回归（Unix）：创建 `file.md` 与 `link.md -> file.md`，经对话框/拖放入口打开 `link.md` 并保存，断言 `link.md` 仍是 symlink、`file.md` 内容更新；另存为到链接路径的行为与选定语义一致；断链/无权限返回错误且无残留临时文件。

7. **Raw 单次替换和全部替换不会进入撤销历史。** [替换处理器](</home/zemi/MyDev/mdoxide/src/app/find_replace.rs#L130-L205>)直接修改正文，只调用[不记录撤销的通知](</home/zemi/MyDev/mdoxide/src/state/document.rs#L1727-L1734>)；[下一帧同步](</home/zemi/MyDev/mdoxide/src/editor/widget.rs#L508-L540>)重建缓冲区，不提交这些操作。**建议：**走统一编辑事务；回归验证已有多步历史时，撤销和重做仍准确对应本次替换。

   - **复审核实：成立。** `MDOxideEditor::replace_current_match` / `replace_all_matches`（`editor/mdoxide/find_replace.rs:34-108`、`134-169`）直接调用 `buffer.remove/insert`（`buffer.rs:91`、`121` 会 push `pending_ops`），但 `handle_replace_current` / `handle_replace_all`（`app/find_replace.rs:130-222`）替换后只读取 `editor.buffer().to_string()` 写入 `tab.content`，再调用 `notify_external_content_change()`（仅 bump `content_version`/`source_epoch`，不记撤销，`document.rs:1731-1734`）。未 `take_pending_ops()`，也未调用 `record_operations_external` / `set_content`。下一帧 `EditorWidget::show` 因 `stored_version != tab_version` 触发 `editor.set_content(&tab.content)`（`widget.rs:534-540`），`set_content` 重建 `TextBuffer`（`editor.rs:397-421`）丢弃 pending ops；随后 `changed` 安全网（`widget.rs:791-805`）对相同内容 diff 为空，不产生历史记录。单次与全部替换均丢失撤销。
   - **整改方式：**
     1. 统一编辑事务：替换结果写回时走 Tab 的编辑入口——例如组装新正文后调用 `tab.set_content(new_content)`（`document.rs:1619-1631` 会 diff 并 `record_operations`、bump `content_version`、bump `source_epoch`），或对 editor 的 `take_pending_ops()` 结果调用 `tab.record_operations_external(ops)`；不要只 `notify_external_content_change()`。
     2. 全部替换作为一个 undo group：替换前 `break_undo_group()` 或在一次 `record_operations` 提交；单次替换也保证不并入相邻打字 group（`break_group` 边界）。
     3. 同步 `MDOxideEditorStorage.content_versions`（或清除该 tab 缓存编辑器，让下一帧无历史丢失地重建），避免 `set_content` 覆盖时丢失刚记录的 ops；结合第 2 项改为以 Tab 正文为唯一真源。
     4. 回归：先进行多步 Raw 编辑（形成多组历史），执行单次替换后 Undo 一次应只撤回替换、Redo 恢复；再执行全部替换，Undo 一次整体恢复全部匹配，Redo 再次替换；检查 `undo_count`/`redo_count` 与正文一致。

8. **重新解码后，撤销和重做仍沿用旧字符坐标。** [切换编码并重新解码](</home/zemi/MyDev/mdoxide/src/state/document.rs#L1358-L1396>)替换正文但保留历史，[撤销和重做](</home/zemi/MyDev/mdoxide/src/state/document.rs#L1633-L1674>)继续对新正文回放旧操作，可能改错字符。**建议：**重解码时重置历史与快照，单改保存编码不重置；回归覆盖字符数改变的文本和预存的撤销、重做记录。

   - **复审核实：成立。** `set_encoding`（`document.rs:1358-1397`）在重新解码 `original_bytes` 后更新 `content`、`original_content`、`content_version`、`source_epoch`、`undo_snapshot_version = u64::MAX`，但未重置 `edit_history`（`self.edit_history` 字段，约 `document.rs:254`）；`undo`/`redo`（`1640-1675`）直接以 `edit_history` 中旧字符偏移操作新正文。对照 `replace_from_disk`（`1407-1464`）已正确重置 `edit_history`（1450-1461）与 `pending_undo_snapshot`。另核实到一个相关行为：重解码后把 `original_content` 设为新正文，未保存修改会被视为已保存（若需要保留应在整改时明确处理）；`set_save_encoding`（`1402-1405`）单改编码不碰正文与历史，应保持。
   - **整改方式：**
     1. 在 `set_encoding` 的重新解码分支复用 `replace_from_disk` 的重置逻辑：`edit_history = if is_large_file { EditHistory::with_max_groups(LARGE_FILE_MAX_UNDO_GROUPS) } else { EditHistory::new() }`；`pending_undo_snapshot = None`；`undo_snapshot_version = u64::MAX`；并按现有规则 clamp/重置光标与选区。
     2. 重解码视为外部正文替换：通知 UI 失效查找结果与源缓存（结合第 2 项），必要时保留原始未保存内容提示用户确认（可另案处理，但需避免静默丢改动）。
     3. `set_save_encoding` 不重置历史。
     4. 回归：准备含多组 undo/redo 历史的文本，切换编码导致字符数变化（如 GBK/UTF-16 中文文本）后断言 `can_undo()==false`/`can_redo()==false`，后续编辑与撤销不 panic、不改错位置；仅调用 `set_save_encoding` 后历史仍可用且撤销结果正确。

9. **默认 HTML 导出遗漏数学公式和 Mermaid 图。** [默认选项](</home/zemi/MyDev/mdoxide/src/export/html_options.rs#L63-L83>)过滤裸 HTML，[预处理](</home/zemi/MyDev/mdoxide/src/export/html.rs#L217-L263>)却将内置公式转成裸 HTML、将 Mermaid 转成注释占位；[生成与回填顺序](</home/zemi/MyDev/mdoxide/src/export/html.rs#L936-L969>)使占位先被 Comrak 过滤。**建议：**把内置组件作为可信节点单独渲染，保留用户裸 HTML 过滤；端到端覆盖行内公式、块公式、Mermaid 与过滤策略。

   - **复审核实：成立。** 默认 `HtmlExportOptions::allow_active_content == false`（`html_options.rs:63-65`、`68-84`），传给 Comrak 的 `render.unsafe_ = options.allow_active_content`（`html.rs:947`）。Comrak 0.22 在 `unsafe_ == false` 时把 raw HTML block/inline 输出为 `<!-- raw HTML omitted -->`（本地源码 `comrak-0.22.0/src/html.rs:674`、`765`）。而 `replace_math_with_images` 生成 `<div class="mdoxide-math-block"><img ...>` / `<img class="mdoxide-math-inline" ...>`（`html.rs:241-264`），`extract_mermaid_fences` 生成 `<!--MDOXIDE-MERMAID-BLOCK:i-->`（`217-234`），二者都被当作 raw HTML 过滤；之后 `inject_mermaid_exports`（`395-417`）找不到占位，数学图片也变为占位注释，故默认导出既无公式也无 Mermaid。
   - **整改方式：**
     1. 让可信内置组件绕开 raw HTML 过滤：预处理阶段把公式与 Mermaid 替换为**唯一纯文本占位 token**（例如 `MDXINLINE0`、`MDXMERMAID0`，需保证不与用户正文冲突，可加随机/文档级唯一前缀），记录替换后的可信 HTML（数学 data URI `<img>`/`<div>`，Mermaid SVG/figure）；这些 token 不是 HTML 标签，Comrak 在 `unsafe_=false` 下会按普通文本保留（注意避免出现在代码块/行内代码中，复用现有 fence/code 扫描跳过逻辑）。
     2. 在 `markdown_to_html_with_plugins` 结果上执行占位回填（可信 HTML 直接替换 token，同时在 `postprocess_images` 之前完成，避免 data URI 再被处理）；用户原始裸 HTML 仍因 `unsafe_=false` 被过滤、被替换为注释。
     3. 当 `allow_active_content == true` 时保留现有透传行为；可选用 Comrak AST/format 插件为内置组件直接输出节点，但需确保不放开用户 raw HTML。
     4. 回归：默认选项导出行内 `$x$`、块级 `$$...$$`、` ```mermaid `，断言输出含 `mdoxide-math-inline`/`mdoxide-math-block`/`mdoxide-mermaid` 且无 `raw HTML omitted` 残留；同一文档包含 `<script>` 与带事件属性的 `<div>` 在默认选项被过滤，在 `allow_active_content=true` 才保留。

10. **长 PDF 代码块不分页，尾部内容不可见。** [布局器](</home/zemi/MyDev/mdoxide/src/export/pdf/render.rs#L253-L274>)一次分配最多换一页，[代码块绘制](</home/zemi/MyDev/mdoxide/src/export/pdf/render.rs#L661-L699>)却把整块输出到该页；超过整页的行会落到页面之外。**建议：**按页剩余高度拆分行和背景；回归检查多页末行可见、短块不额外换页。

    - **复审核实：成立。** `reserve(height)`（`render.rs:259-270`）仅在 `height > available && page_has_content` 时调用一次 `page_break()`，随后无条件 `self.cursor_y += height`；`render_code_block`（`661-700`）计算整块 `block_height`（含 padding）后调用一次 `reserve`，把一块背景矩形和所有文本行 op 全部推到当前页。当块高超过当前剩余空间（尤其超过整页可用高度，`page_break` 后仍超出 `content_bottom`）时，超出部分绘制在页外/被裁剪，尾部不可见；单行超宽也无换行/裁剪处理。
    - **整改方式：**
      1. 重写 `render_code_block` 为逐页布局：不再对整块调用 `reserve(block_height)`；按 `available = content_bottom - cursor_y` 计算当前页可容纳行数（扣除该页上下 padding），逐行输出；当前页放不下下一行时 `page_break()`，新页重新计算并在该页绘制对应的背景矩形/边框（背景高度按本页实际行数 + padding），保证每页内容在 `content_bottom` 内。
      2. 单页至少容纳 1 行，避免死循环；超过整页的单个超长行可按宽度裁剪或按字符换行（至少不画出页面）；短代码块保持一次布局，不在未超过剩余空间时额外换页；空代码块保留最小高度。
      3. 回归：构造行数超过 3 页的代码块，导出 PDF 断言页数合理、每页背景矩形闭合、最后一页末行文本 op 的 y 坐标位于页面内容区；短代码块（几行）页数不增加；跨页边界单行不丢失。

11. **默认自包含 HTML 可能未嵌入中文文件名的本地图片。** [默认自包含选项](</home/zemi/MyDev/mdoxide/src/export/html_options.rs#L68-L83>)下，[图片后处理](</home/zemi/MyDev/mdoxide/src/export/html.rs#L528-L554>)直接把 Comrak 百分号编码后的 `src` 当磁盘路径，读取失败后保留原链接；单独分享 HTML 时图片缺失。**建议：**区分 URL 与文件路径，解析后再读取；回归覆盖中文名、空格名及 ASCII 名，并核对嵌入数据。

    - **复审核实：成立。** Comrak 的 `escape_href`（本地源码 `comrak-0.22.0/src/html.rs:303-353`）把不在 `HREF_SAFE` 的字节逐字节编码为 `%XX`，包含 UTF-8 中文字节与空格；因此渲染后的 `<img src="...">` 是百分号编码路径。`postprocess_images`（`html.rs:522-555`）在 `embed=true`（默认 `self_contained=true`，`html_options.rs:71`）时直接 `base_dir.join(src)` 并 `std::fs::read`，未做 percent-decode，读取失败后返回原 `src`（`553`）；默认导出即留下无法加载的编码路径，单独分享时图片缺失。`guess_mime(&path)` 也基于未解码路径。`postprocess_links` 对本地链接存在同类风险（可一并修复）。
    - **整改方式：**
      1. 在 `postprocess_images` 中先区分 `http://`、`https://`、`data:`、`#` 片段与本地路径；对本地 `src` 做 percent-decode（不新增依赖：可利用现有 `url = "2"` 依赖构造/解析本地 URL 后 `to_file_path()`，或实现一个小的 percent-decode helper，注意 `+` 不应转空格、保留 `#`/`?` 语义需先拆分 fragment/query；若链接含 `?`/`#` 按本地路径规则处理或提示）。
      2. 解码后的路径再 `base_dir.join()` 读取；`guess_mime` 使用解码后的真实路径；`embed` 成功生成 `data:<mime>;base64,...`；读取失败保留原链接并 `warn!`（避免静默），可选在导出报告中列出未嵌入项。
      3. 对 `postprocess_links` 复用同一 URL→本地路径解析，保持相对链接导出可读。
      4. 回归：分别准备中文名（如 `图片 1.png`）、含空格名、ASCII 名图片，默认自包含导出检查 `src` 均为 `data:image/png;base64,` 且解码长度与文件一致；非自包含导出检查相对路径可被解析；外链/`data:` 不被改写。

12. **运行代码块时，超时和停止没有覆盖输出回收。** [执行循环](</home/zemi/MyDev/mdoxide/src/markdown/code_execution.rs#L529-L569>)在直接子进程退出后阻塞等待管道线程；若后代仍持有写端，等待期间不再检查停止或期限。**建议：**用统一硬期限管理受管进程和可取消 I/O；回归验证直接子进程结束但输出尚未关闭时，状态仍能在期限内收尾。

    - **复审核实：成立。** `wait_child`（`code_execution.rs:512-571`）先起 stdout/stderr 读取线程，主循环检查 cancel 标志与 `start.elapsed() > timeout`；但当 `child.try_wait()` 返回 `Ok(Some(status))` 时直接 `join_readers()`（`563-566`）并返回，join 期间不再检查 cancel/deadline。若直接子进程已退出而后代进程仍继承并持有 stdout/stderr 写端，reader 的 `read()` 不会返回 EOF，`join_readers()` 无限阻塞；cancel/timeout 分支虽然先 `kill_child_tree` 再 join，但若仍有未被杀的进程持有写端（或 kill 未覆盖后代），join 同样阻塞，停止和超时失效。
    - **整改方式：**
      1. 用统一硬期限状态机替代「阻塞 join」：reader 线程不直接被无期限 join；读取完成通过 `mpsc::Receiver`/共享状态通知主循环。主循环同时轮询 `child.try_wait()` 与读取结束状态，所有路径都受 `start.elapsed() <= timeout` 和 cancel 检查约束；deadline 到达或用户停止时先对子进程树 kill（Unix 使用进程组/killpg 或确保 `kill_child_tree` 覆盖全部后代；Windows 用 Job Object / 树形终止），再关闭/丢弃管道读端使 reader 退出。
      2. 回收阶段也设置剩余期限（例如 `deadline = start + timeout`，不论 child 是否已退出，回收/join 都只能进行到 deadline；超时则 detach reader 并返回 `TimedOut`/`Cancelled`，不能让 UI 线程无限等待）。如保持 `join` 不可取消，可改为 reader 线程结束时发送完成信号，主循环用 `recv_timeout(剩余期限)` 等待。
      3. 明确状态优先级：cancel 或 timeout 在回收期间到达时返回对应错误，不返回虚假的成功退出码。
      4. 回归：构造直接子进程退出但后台后代继续持有 stdout 写端的命令（如 `sh -c 'sleep 100 & echo ok'`，管道未关闭），断言 `wait_child` 在 timeout 内返回 `TimedOut`/在停止时返回 `Cancelled`；正常命令输出完整、退出码正确。

13. **隐藏集成终端或进入禅模式时，PTY 输出可以无界积压。** [PTY 线程](</home/zemi/MyDev/mdoxide/src/terminal/pty.rs#L120-L142>)持续写入无界通道，[消费](</home/zemi/MyDev/mdoxide/src/ui/terminal_panel.rs#L1179-L1180>)却依赖[面板绘制条件](</home/zemi/MyDev/mdoxide/src/app/mod.rs#L1927-L1929>)。**建议：**限制队列字节数并设置背压，把有预算的消费移出绘制路径；回归覆盖隐藏期间持续输出时的内存上界和恢复显示。

    - **复审核实：成立。** `pty.rs:121` 使用 `mpsc::channel::<Vec<u8>>()`（无界）；reader 线程（`125-153`）循环 `reader.read` 后 `data_tx.send(buf[..n].to_vec())`，仅在 receiver 断开时退出。消费侧 `Terminal::read`（`terminal/mod.rs:257-266`）每次只 `try_recv` 一个块，`TerminalManager::poll_all`（`terminal/mod.rs:905`）只在 `TerminalPanel::show`（`ui/terminal_panel.rs:1156-1180`）调用，而 `show` 仅在 `terminal_panel_state.is_visible() && !zen_mode` 时进入（`app/mod.rs:1929-1934`）。隐藏面板或禅模式下没有消费，持续输出的进程会让通道和内存无界增长。
    - **整改方式：**
      1. 把 PTY 输出通道改为有界并施加背压：例如 `mpsc::sync_channel` + 固定块数，或自定义 `Mutex<VecDeque<u8>> + 容量上限 + Condvar`，达到字节/块上限时让 reader 线程阻塞在发送/写入，不无限缓存；保留完整输出语义（背压优于静默丢数据）。
      2. 把消费移出绘制路径：在每帧 update（或独立定时器/后台线程）中无条件调用终端输出消费（`manager.poll_all()`），即使面板隐藏或处于 zen mode 也处理 PTY 数据并维护 screen/scrollback（scrollback 本身受 `terminal_scrollback_lines` 限制）；绘制路径不再承担唯一消费职责。
      3. 恢复显示时直接从最新 screen 状态渲染，不出现恢复卡顿；终端输入（Ctrl+C 等）在隐藏期间仍可送达（写端不受影响）。
      4. 回归：隐藏面板与 zen mode 下运行持续高速输出命令一段时间，断言通道/内存有明确上界（不随输出线性增长）、进程可响应停止/Ctrl+C；重新显示后终端内容正确、无丢帧/卡死。

14. **并发启动可能产生两个主实例。** [实例检测](</home/zemi/MyDev/mdoxide/src/single_instance.rs#L36-L82>)先读端口记录，再各自绑定随机端口，未进行独占获取；[退出清理](</home/zemi/MyDev/mdoxide/src/single_instance.rs#L298-L312>)也不核验记录归属。**建议：**让每用户独占锁与端口元数据分离；回归验证并行启动只有一个拥有者，其他实例的退出不会删除记录。

    - **复审核实：成立。** `try_acquire_instance`（`single_instance.rs:36-58`）先 `read_lock_port`，连接失败即删除 lock 文件，再调用 `create_listener`（`61-95`）：绑定 `127.0.0.1:0` 后通过 `write_lock_file`（`205-215`，普通 `fs::write`）写端口、`write_pid_file` 写 pid。整个“检查-绑定-写记录”流程没有原子独占/互斥；并发启动时两个进程都可能读不到有效记录并各自成为主实例，后写者覆盖 lock/pid。`Drop`（`298-314`）只检查文件存在就删除，不比对 pid/port/是否由本进程写入，因此非拥有者退出也会删掉当前主实例的记录。
    - **整改方式：**
      1. 用每用户 OS 独占锁作为唯一主实例判定：Unix 对固定锁文件（如 `{config}/instance.lock`）以读写模式打开并用独占非阻塞锁（Rust 标准库 `File::try_lock`/`lock`，当前 stable 工具链可用；或等价 flock）持有到进程退出；Windows 使用命名 mutex 或 `create_new` 锁文件配合 pid 存活检测。只有成功获取锁的进程才是 primary。
      2. 端口/pid 元数据与锁分离（如 `instance.port`），只由持锁进程写入（先写临时文件再 rename 或直接写入+fsync）；启动失败的实例读取元数据重试连接并转发路径，随后正常退出（不获取锁，因此不写/不删元数据）。如遇前实例正在启动、端口尚未写入，短暂重试后退出或提示，避免双主。
      3. `Drop` 仅在持有锁且确认元数据属于本进程（核对 pid/端口或直接仅由锁持有者清理）时才删除端口/pid 文件；释放锁最后进行。非拥有者绝不删除记录。
      4. 回归：并行启动多个进程（测试中同时启动 N 个）断言只有一个 primary、lock/port 指向其监听端口，其余实例自动退出/转发；让失败实例 drop 后主实例记录仍在；模拟陈旧 lock（死进程）可被回收并产生新 primary。

15. **发布 tag 与安装后的程序版本可能不一致。** [发布流程](</home/zemi/MyDev/mdoxide/.github/workflows/release.yml#L3-L6>)接收 `v*` tag，[Windows 安装包](</home/zemi/MyDev/mdoxide/.github/workflows/release.yml#L74-L92>)采用 tag，而应用及 Linux 包以 [Cargo 版本](</home/zemi/MyDev/mdoxide/docs/packaging.md#L51-L57>)为准；[更新检查](</home/zemi/MyDev/mdoxide/src/update.rs#L131-L156>)可能在安装后仍提示更新。**建议：**矩阵构建前校验 tag 与版本的映射；检查通过时再验证安装包元数据与程序版本一致。

    - **复审核实：成立。** `release.yml:1-6` 仅对 `v*` tag 触发，全流程无版本校验；Windows job 用 `${{ github.ref_name }}`.TrimStart('v') 作为 NSIS `/DVERSION`（`87-92`），Linux job 的 `cargo deb --no-build` / `cargo generate-rpm`（`40-48`）读取 `Cargo.toml` version（`docs/packaging.md:57` 声明唯一来源为 `Cargo.toml`）；应用 `CURRENT_VERSION = env!("CARGO_PKG_VERSION")`（`update.rs:11`），更新检查用 tag 与 `CURRENT_VERSION` 比较（`131-157`）。tag 与 Cargo 版本不一致时，安装包/二进制版本与 Release tag 脱节，更新检查可能反复提示。另：`mdoxide.nsi:1-3` 还硬编码了 fallback `VERSION "0.8.7"`，本地构建不传 `/DVERSION` 时也会与 Cargo 版本漂移。
    - **整改方式：**
      1. 在 release workflow 增加前置 `version-check` job：解析 `GITHUB_REF_NAME`（去 `v`），与 `Cargo.toml`（可通过 `cargo metadata --no-deps --format-version 1` 读取，或直接解析）的 version 比较，不相等则失败；所有构建 job `needs: version-check`。工作流非 tag 触发（`workflow_dispatch`）可跳过或从输入校验。
      2. Windows 安装包版本取自校验通过的版本（与 Cargo 一致），从校验 job 输出或直接读取 `Cargo.toml`，不再仅依赖 tag；同时移除 NSIS 脚本中硬编码的版本 fallback（改为必填 `/DVERSION` 或从项目版本文件读取并校验）。
      3. 发布 job 在生成 checksums/发布前验证产物元数据一致性：`.deb`（`dpkg-deb -f ... Version`）、`.rpm`（`rpm -qp --qf '%{VERSION}'`）、Windows 安装包/程序版本（如运行构建出的 `mdoxide --version` 或读取 exe/安装包版本资源）应与 tag/Cargo 版本一致，失败则中止发布。
      4. 回归：模拟 tag 与 `Cargo.toml` 不一致时 workflow 校验 step 返回非零；版本一致时产物版本字段全部等于预期。

16. **Windows 升级不记住自定义安装目录。** [安装脚本](</home/zemi/MyDev/mdoxide/installer/windows/mdoxide.nsi#L16-L48>)允许改目录，但再次运行仍默认到固定路径，并覆盖同架构的卸载登记；旧安装可能留在原目录。**建议：**按架构读写安装位置并兼容旧登记；回归覆盖自定义目录升级、卸载及双架构并存。

    - **复审核实：成立。** `mdoxide.nsi:16-25` 按架构区分 `APP_LABEL`/`INSTALL_DIR_NAME`/`REG_KEY`（x64 为 `MDOxide`，arm64 为 `MDOxide-ARM64`，双架构卸载键确实分离）；`InstallDir "$PROGRAMFILES64\${INSTALL_DIR_NAME}"`（`30`）固定默认目录，`Page directory`（`33`）允许修改，但脚本未设置 `InstallDirRegKey`，也未在安装 section 把实际 `$INSTDIR` 写入注册表（`36-49`）。再次安装同架构时默认回到固定路径，覆盖同一 `REG_KEY` 的 `DisplayName`/`DisplayVersion`/`UninstallString`（指向新目录），原自定义目录中的旧文件不会被清理或更新。卸载 section（`51-60`）也仅按 `$INSTDIR` 删除当前目录。
    - **整改方式：**
      1. 安装 section 将 `$INSTDIR` 写入注册表（建议写入卸载键的 `InstallLocation`，或按架构使用独立键如 `HKLM\Software\MDOxide\${ARCH}` 的 `InstallDir`）；在脚本顶部设置 `InstallDirRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}" "InstallLocation"`（或对应专用键），使安装向导默认读取上次安装目录，同时兼容旧版本没有 `InstallLocation` 的情况（回退到固定默认）。
      2. 升级检测：安装时若注册表记录旧目录且与新 `$INSTDIR` 不同，明确处理（提示迁移或清理旧目录的旧 exe/快捷方式/卸载器），避免旧安装残留；快捷方式按 `$DESKTOP`/`$SMPROGRAMS` 固定名覆盖，确保指向新路径。
      3. 卸载时删除 `InstallLocation` 及架构专属键，只清理对应架构的快捷方式与注册表；保持 `MDOxide` 与 `MDOxide-ARM64` 的目录/键完全分离。
      4. 回归：在同一架构下自定义目录安装 → 再次运行安装包（升级），断言默认目录为上次自定义目录、升级后旧目录无残留文件/快捷方式指向正确、卸载清理注册表；x64 与 arm64 分别安装到各自目录，互相不覆盖且可独立卸载。

17. **Linux 本地打包缺工具时仍可能返回成功。** [打包脚本](</home/zemi/MyDev/mdoxide/scripts/package-linux.sh#L17-L38>)只打印工具缺失，最后由目录列表决定退出状态，旧产物也可能混入。**建议：**前置检查工具，在干净的暂存目录核验本次两个产物；回归缺任一工具时必须非零退出。

    - **复审核实：成立。** `package-linux.sh` 使用 `set -euo pipefail`（`8`），但 `cargo-deb` 与 `cargo-generate-rpm` 检查写在 `if command -v ...; then ... else echo ... >&2; fi`（`23-28`、`31-36`），else 分支成功返回 0，脚本继续执行；最后 `ls -lh dist/`（`38`）成功时进程退出码为 0。`dist/` 未清理，`cp target/debian/*.deb dist/`、`cp target/generate-rpm/*.rpm dist/` 会把旧版本或陈旧构建产物一并复制/混入，无法保证本次两个产物都新鲜存在。
    - **整改方式：**
      1. 在构建/打包前前置检查依赖：`for tool in cargo-deb cargo-generate-rpm; do command -v "$tool" >/dev/null || { echo "missing $tool ..." >&2; exit 1; }; done`，缺少任一工具立即非零退出（`--skip-build` 路径同样检查）。
      2. 使用干净暂存目录收集本次产物（`tmpdir=$(mktemp -d)` + `trap 'rm -rf "$tmpdir"' EXIT`），分别让 `cargo deb --no-build` / `cargo generate-rpm` 输出到暂存目录（或使用其输出目录参数/移动本次生成文件），再核对本次期望的 `.deb` 与 `.rpm` 各存在且非空（可按 Cargo.toml version 匹配文件名）。
      3. 仅在校验通过后把本次产物复制到 `dist/`，并先移除 `dist/` 中同类的旧包（或清空旧产物），避免旧文件混入；任何步骤失败返回非零。
      4. 回归：构造 PATH 缺失 `cargo-deb` 或 `cargo-generate-rpm` 的环境运行脚本，断言退出码非 0 且不产出/不混入旧包；正常环境下 `dist/` 中恰有本次版本的两个新产物。

## 验证与边界

- `cargo test --locked --offline`：Linux、Rust/Cargo 1.95.0，默认特性；1685 项通过、0 项失败、6 项忽略（退出 0）。这是现有测试结果，不代表上述缺陷逐项复现或有回归覆盖。
- `cargo fmt --all -- --check`：未通过（退出 1，51 个文件、290 处差异段）；未运行自动格式化。`cargo clippy --locked --offline --all-targets --all-features -- -D warnings`：离线缺 `poll-promise v0.3.0`（退出 101），未获得 lint 结论。
- 可保留的设计：[普通文件原子写入](</home/zemi/MyDev/mdoxide/src/files/atomic.rs#L13-L44>)有[创建、替换、Unix 权限测试](</home/zemi/MyDev/mdoxide/src/files/atomic.rs#L59-L88>)；[预览 AST 缓存](</home/zemi/MyDev/mdoxide/src/markdown/cache.rs#L56-L112>)按条目数和估算体积执行淘汰；[围栏代码执行](</home/zemi/MyDev/mdoxide/src/config/settings.rs#L2736-L2742>)默认关闭。
- 未执行 GUI 逐项复现、Windows/ARM64 构建安装或发布流程；[现有 CI](</home/zemi/MyDev/mdoxide/.github/workflows/ci.yml#L18-L56>)配置了 Linux 和 Windows 的默认特性检查。未修改源码或发布配置。
- **复审说明（2026-12-15）：** 本次复审只做静态代码核对，未运行测试或 GUI 复现，未修改源码或发布配置；仅在本文件写入逐项复审核实与整改方式。复审基线为当前 `master` 的 `a1b09fe`。逐项结论：17 项均成立；P2-6 的触发范围限定为非 CLI 打开入口，P1-2 补充 `central_panel.rs:821` 的 Unicode 切片 panic 与 Rendered 模式下替换静默失效路径。

## 整改记录（v0.9.0）

以下整改已全部合入并随 v0.9.0 发布：

- **P1-1 保存守卫**：`Tab::can_save()`（`Document + Ready`）；`save_active_tab` / `save_active_tab_as` / `save_all_modified_path_tabs` 与 `handle_save_file` / `handle_save_as_file` 统一校验；回归测试覆盖预览、加载中、加载失败与正常文档。
- **P1-2 查找替换**：`FindState` 增加 `bound_tab_id` / `bound_content_version` 与 `find_matches_for` / `matches_bound_to`；切换标签清理匹配并触发防抖重搜；`central_panel` 删除过期匹配或用 `floor_char_boundary` 安全切片；替换改为在 Tab 正文上执行并走 `break_undo_group` + `set_content` 事务；`replace_current` / `replace_all` 跳过非法 UTF-8/越界范围。
- **P1-3 磁盘冲突**：`Document.disk_baseline_hash` 在打开/保存/外部重载/加载完成时维护；`check_disk_baseline` 在写入前比较磁盘字节；新增 `Error::ExternalChangeConflict`、`UiState` 冲突字段与对话框（与磁盘版本比较 / 另存为 / 覆盖 / 取消）；批量保存记录首个冲突并跳过覆盖。
- **P1-4 工作区搜索**：`find_literal_matches_case_sensitive` 按匹配长度非重叠推进，永不切到多字节字符内部；中文/emoji/ASCII 测试覆盖。
- **P2-5 退出恢复**：`save_recovery_content` 返回 `bool`；`on_exit` 仅在 `recovery_ok && session_ok` 时删除崩溃恢复快照。
- **P2-6 符号链接**：`write_atomic` 新增 `resolve_write_target`（Unix 解析符号链接链）；Unix 链接保留且目标更新测试。
- **P2-7 替换撤销**：随 P1-2 统一事务修复，单次与全部替换均记录为独立撤销组；测试验证 undo/redo。
- **P2-8 重解码历史**：`set_encoding` 重新解码分支重置 `edit_history` / `pending_undo_snapshot`；`set_save_encoding` 保留历史；测试验证字符数变化后历史清空。
- **P2-9 HTML 导出**：公式与 Mermaid 改用不可冲突的纯文本可信 token，Comrak 渲染后回填真实 HTML（`<p>token</p>` 块级替换）；默认配置仍过滤裸 HTML；测试覆盖行内/块级公式、Mermaid 与 `<script>`/事件属性过滤。
- **P2-10 PDF 代码块**：`render_code_block` 逐页计算可容纳行数、拆分背景与文本，末行保持在 `content_bottom` 内；测试验证多页与短块不分页。
- **P2-11 图片嵌入**：新增 `percent_decode` / `local_path_from_url`；`postprocess_images` 与 `postprocess_links` 解码后再解析路径；测试覆盖中文名、空格名与 ASCII 名。
- **P2-12 代码执行**：`wait_child` 通过完成通道与主循环轮询回收读取线程，取消/超时覆盖回收阶段且不再阻塞 `join`；测试覆盖子进程退出但后代持有写端的情形。
- **P2-13 终端**：PTY 输出改为 `VecDeque` + `Mutex`/`Condvar` 的 4 MiB 有界队列并施加背压；`update` 每帧无条件 `poll_all()`，隐藏/禅模式仍消费。
- **P2-14 单实例**：`try_acquire_instance` 使用 `File::try_lock` 每用户独占锁；只有持锁者写/清端口与 pid，二次实例等待转发后退出；测试验证独占锁阻塞第二打开者。
- **P2-15 发布版本**：`release.yml` 新增 `version-check` job 比较 tag 与 `Cargo.toml` 版本，Windows 安装包取校验后的版本，发布前校验 DEB/RPM/安装包版本。
- **P2-16 Windows 升级**：NSIS 读写 `InstallLocation`、`InstallDirRegKey`，旧登记缺失时由 `UninstallString` 推导目录，升级清理旧目录，`/DVERSION` 必填。
- **P2-17 Linux 打包**：脚本前置检查工具、清理旧输出目录、核验本次 DEB/RPM 版本，再替换 `dist/` 同类旧包。

验证：`cargo check --locked --all-targets` 通过且无告警；完整测试与双平台构建由 GitHub Actions 执行。
