# MDOxide 品牌规范

> 状态：已替换为 MDOxide 自有图标（深蓝圆角底 + 浅色 "M" + 橙色向下箭头），源文件与生成脚本见 `assets/icons/`。

## 品牌定位

**MDOxide** —— 用 Rust 编写的原生 Markdown 编辑器，无 WebView、无 Electron。
名字 = **MD**（Markdown）+ **Oxide**（Rust 生态意象）。

## 品牌色

| 用途 | 色值 | 说明 |
|------|------|------|
| 强调色（默认） | `#409EFF` | MarkText 蓝，用户可在设置中修改；常量见 `src/theme/accent.rs` |
| 亮色背景 | `#FFFFFF` / `#FAFAFA` / `#F5F5F5` | 主背景 / 次背景 / 三级背景，见 `src/theme/mod.rs` |
| 暗色背景 | `#282C34` / `#21252B` / `#2C313A` | 同上 |
| 正文（亮） | `#333333` | MarkText 正文色 |
| 正文（暗） | `#ABB2BF` | MarkText 暗色正文色 |

> 主题色值以 `src/theme/` 中的实现为准；另有 `DuskfoxBlurred` 半透明主题。

## 资源位置

```
assets/icons/
├── icon_16.png … icon_512.png      # 应用图标（eframe 运行时读取 icon_256.png）
├── icon_1024_transparent.png, icon-1024x1024.png  # 1024px 源图
├── windows/{app.ico, app.rc}       # Windows 可执行文件图标（build.rs 嵌入）
├── linux/<size>x<size>/dev.mdoxide.app.png  # Linux 图标，按 XDG 目录安装
└── generate_icons.py, generate_all_icons.py # 生成脚本（Pillow）
assets/linux/dev.mdoxide.app.desktop # 桌面入口
assets/linux/dev.mdoxide.app.metainfo.xml
```

## 生成图标

```bash
cd assets/icons
python3 generate_icons.py     # 生成多尺寸 PNG
python3 generate_all_icons.py # 同步 Linux / Windows 图标集（需要 Pillow）
```

## Linux 安装

```bash
cp assets/linux/dev.mdoxide.app.desktop ~/.local/share/applications/
for size in 16 32 48 64 128 256 512; do
  mkdir -p ~/.local/share/icons/hicolor/${size}x${size}/apps
  cp assets/icons/linux/${size}x${size}/dev.mdoxide.app.png \
     ~/.local/share/icons/hicolor/${size}x${size}/apps/dev.mdoxide.app.png
done
gtk-update-icon-cache ~/.local/share/icons/hicolor/
```

## 使用规范

- 图标四周保留 ≥10% 留白，不拉伸、不改色
- 不在复杂纹理背景上使用
- 不将图标用于非 MDOxide 项目
