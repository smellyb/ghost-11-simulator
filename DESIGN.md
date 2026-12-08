# Symantec Ghost 11.0.2 模拟器设计方案（Rust）

## 1. 项目目标与原则

- **定位**：供学生上课模拟练习使用的 **Symantec Ghost 11.0.2 (Build 1573)** 模拟器。
- **核心约束**：
  1. **不增加额外功能**：不添加任何教学侧边栏、提示弹窗、评分面板、现代工具栏、快捷键提示条、自定义菜单或现代皮肤。程序打开即进入原汁原味的 Ghost 11.0.2 界面。
  2. **界面与功能完全还原**：严格还原 Ghost 11.0.2 的 VGA 640×480 经典蓝底灰框 3D 凹凸立体风格、Symantec Ghost 标志、级联菜单、全部交互对话框、进度界面、错误提示、快捷键与鼠标操作。
  3. **100% 虚拟化安全运行**：严禁读写宿主机真实磁盘或分区。所有磁盘、分区、文件系统与 `.GHO`/`.GHS` 镜像均运行在内存虚拟存储模型中；每次启动自动初始化标准教学盘状态，关闭即复原，适合机房重复教学。

---

## 2. 技术架构选型

- **语言**：Rust（2021 edition）
- **图形渲染**：`winit` + `softbuffer`（纯 CPU 640×480 逻辑像素帧缓冲 + 内置 VGA 8×16/8×14 点阵字体，保持 4:3 比例自适应缩放，默认窗口 960×720）。
  - **原因**：
    - Ghost 11.0.2 本身运行于 DOS/PE 下的 VGA 640×480 图形模式（非纯字符终端），使用像素帧缓冲可 100% 还原 1px 3D 凹凸边框、虚线焦点框、单选/复选框、下拉列表、Symantec Ghost 标志、进度条与经典 16 色 VGA 调色板。
    - 零 OpenGL/DirectX/Vulkan 驱动依赖，在老旧机房电脑、无独显或虚拟机环境下均可直接双击单个 `.exe` 稳定运行。
    - 无需外部字体或资源文件，编译为独立可执行文件。
- **模块划分**：
  ```text
  D:\AI\ghostsml\
  ├── Cargo.toml
  ├── DESIGN.md
  └── src/
      ├── main.rs            # 入口、winit 事件循环、softbuffer 帧提交与 4:3 缩放坐标映射
      ├── model/
      │   ├── mod.rs
      │   ├── disk.rs        # 虚拟物理磁盘、分区表(MBR Primary/Logical)、文件系统条目
      │   ├── image.rs       # 虚拟 .GHO / .GHS 镜像元数据（分区镜像/整盘镜像、压缩比、校验）
      │   └── options.rs     # Ghost Options 全部选项卡配置状态（Span/CRC, Misc 等）
      ├── sim/
      │   ├── mod.rs
      │   ├── engine.rs      # 克隆/备份/还原/校验仿真引擎（进度、速率、耗时、状态变更）
      │   └── preset.rs      # 教学初始虚拟硬盘与示例镜像初始化
      ├── app/
      │   ├── mod.rs
      │   ├── state.rs       # 界面状态机（Splash、主菜单、各向导步骤、对话框栈、进度、重启）
      │   ├── workflow.rs    # Local Disk/Partition/Check、Peer to Peer、GhostCast、Options、Quit 完整流程
      │   └── input.rs       # 键盘（方向键/Tab/Enter/Esc/Alt热键/文本输入）与鼠标（点击/双击/悬停）处理
      └── ui/
          ├── mod.rs
          ├── palette.rs     # 经典 Ghost VGA 调色板与颜色常量
          ├── font.rs        # 内置 VGA CP437 8×16 点阵字库与文本绘制（支持下划线热键）
          ├── canvas.rs      # 640×480 帧缓冲绘图原语（3D 凹凸框、按钮、列表、进度条、Ghost Logo）
          └── render.rs      # 各界面/菜单/对话框/进度页像素级渲染
  ```

---

## 3. 视觉与界面还原规范（640×480 逻辑分辨率，严格对照实机截图）

### 3.1 经典配色与整体画布结构
- **外层背景（四周约 16px 边距）**：经典 **蓝色大理石/斑驳纹理壁纸**（以 `#0038C8` 为基底，叠加 `#001C88` / `#002EA8` / `#0848D8` / `#2868F0` 的确定性程序化颗粒纹理，而非纯平深蓝）。
- **主窗口灰框（居中覆盖大部分画布，约 `Rect(16, 20, 608, 434)`）**：
  - 右侧与底部带 **深色半透明/网点投影（Drop Shadow）**，落在蓝色纹理背景之上。
  - 外框为 1px 亮白/浅灰左上高光 + 深灰右下阴影。
  - 主工作区底色为 **中灰 `#848484`**（非深蓝底）。
  - **顶部标题栏（位于主灰框内部最上方）**：同色中灰底 + 底部 2px 凹陷分隔线；文字为 **白色 `#FFFFFF` + 右下 1px 黑色投影**：
    `Symantec Ghost 11.0.2   Copyright (C) 1998-2007 Symantec Corporation. All rights reserved.`
  - **无底部状态条**（版本与版权信息位于主灰框顶部标题栏）。
  - **底部居中 Symantec 标志**：在主灰框底端居中绘制经典 **黑白圆形太极/S 弧线 Symantec 徽标** + 黑色加粗小写 **`symantec.`** 字样。

### 3.2 级联菜单还原（左下角，完全对照原版）
- **菜单面板**：浅中灰 `#A0A0A0`，1px 亮/暗 3D 边框 + 右下深色投影。
- **左侧竖排标题条（每级菜单最左侧约 18px 宽，深灰 `#848484` 底）**：
  - 文字 **逆时针旋转 90°** 自下而上竖排显示黑色文字：
    - 根菜单：`Symantec`
    - `Local` 子菜单：`Action`
    - `Disk` / `Partition` / `Check` 子菜单：`Disk` / `Partition` / `Check`
    - `Peer to peer` / `GhostCast` 子菜单：`Peer to peer` / `GhostCast`
- **菜单分组与分隔线**：
  - 根菜单：`Local` | 分隔线 | `Peer to peer`、`GhostCast` | 分隔线 | `Options`、`Help`、`Quit`（新增 `Help` 项，点击弹出经典帮助/关于信息）。
  - `Local`：`Disk`、`Partition` | 分隔线 | `Check`。
  - `Disk`：`To Disk`、`To Image` | 分隔线 | `From Image`。
  - `Partition`：`To Partition`、`To Image` | 分隔线 | `From Image`。
- **菜单项高亮样式**：
  - 未选中项：黑色文字 + 下划线热键。
  - 选中项：**经典 3D 凹凸灰框**（白亮左上边框 + 暗灰右下边框，中灰底）+ **白色文字**（与原版实机一致，而非深蓝实心条）。
  - 含子菜单项右侧绘制黑色实心右箭头 `►`。
- **层级错位**：子菜单略微重叠于上级菜单右缘并小幅下移，带投影层次感。

### 3.3 交互方式还原
- **鼠标**：悬停高亮菜单项、单击展开子菜单/选中列表行/点击按钮/切换选项卡、双击进入文件夹或确认列表选择。
- **键盘**：
  - `↑` `↓` `←` `→`：菜单级联导航、表格行移动、按钮/单选切换
  - `Tab` / `Shift+Tab`：对话框内控件焦点循环（带 1px 虚线焦点框）
  - `Enter` / `Space`：确认当前按钮或菜单项
  - `Esc`：关闭子菜单或取消当前对话框返回上一步
  - 菜单热键（带下划线字母，如 `L` Local、`D` Disk、`P` Partition、`C` Check、`O` Options、`Q` Quit）

---

## 4. 功能与操作流程完全还原

### 4.1 启动欢迎框（About Symantec Ghost）
- 启动后默认弹出居中对话框：
  - 标题：`About Symantec Ghost`
  - 正文：
    - `Symantec Ghost`
    - `Version 11.0.2.1573`
    - `Copyright (c) 1998-2007 Symantec Corporation.`
    - `All rights reserved.`
  - 按钮：`[ OK ]`（确认后展开左下角主菜单）

### 4.2 主菜单结构（与 Ghost 11.0.2 完全一致）
1. **Local** `►`
   - **Disk** `►`
     - **To Disk**（整盘对拷）
     - **To Image**（整盘备份为 `.GHO`）
     - **From Image**（从 `.GHO` 还原整盘）
   - **Partition** `►`
     - **To Partition**（分区对拷）
     - **To Image**（分区备份为 `.GHO`）
     - **From Image**（从 `.GHO` 还原分区）
   - **Check** `►`
     - **Image File**（校验 `.GHO` 镜像完整性）
     - **Disk**（校验本地磁盘完整性）
2. **Peer to Peer** `►`
   - **LPT** / **USB** / **TCP/IP**（展开 Master / Slave，进入经典连接等待/提示框并支持 Cancel 返回）
3. **GhostCast** `►`
   - **Unicast** / **Multicast** / **Directed Broadcast**（弹出经典 `Session Name` 输入框与连接/取消提示）
4. **Options**
   - 弹出经典多标签配置对话框：`Span/CRC`、`Misc`、`Tape/SCSI`、`Image/Tape`、`External`、`NetBIOS`、`Multicast`。
   - 关键选项真实联动：如 `Span`（启用分卷及分卷大小 MB）、`Auto Name`、`Ignore CRC errors`、`Verify` 等。
5. **Quit**
   - 弹出确认对话框：`Are you sure you want to quit?` -> `[ Yes ]` / `[ No ]`。选择 `Yes` 退出程序。

### 4.3 Local 核心流程逐屏还原

#### (1) Local → Partition → To Image
1. **Select local source drive by clicking on the drive number**：
   - 表格列：`Drive` | `Size (MB)` | `Type` | `Cylinders` | `Heads` | `Sectors` | `Description`
2. **Select source partition(s) from Basic drive: N**：
   - 表格列：`Part` | `Type` | `ID` | `Description` | `Volume Label` | `Size in MB` | `Data in MB`
3. **File name to copy image to**（Ghost 经典文件保存对话框）：
   - `Look in:` 下拉框列出所有可用虚拟分区（格式如 `1:1 [SYSTEM] NTFS drive`、`1:2 [DATA] NTFS drive`、`1:3 [BACKUP] NTFS drive`、`2:1 [NEWVOL] FAT32 drive`）
   - **原版校验规则**：禁止将镜像保存到正在备份的源分区自身（选择时提示经典错误对话框）。
   - 中部文件列表支持 `[..]` 返回上级、双击目录进入、新建文件夹；底部 `File name:` 输入框（自动补全 `.GHO`）、`Files of type: Ghost Image Files (*.GHO)`、`[ Save ]` / `[ Cancel ]`。
4. **Compress Image**：
   - `Compress Image file?` -> `[ No ]` `[ Fast ]` `[ High ]`
   - 影响虚拟镜像输出大小（No≈100%，Fast≈65%，High≈48%）与进度条速率。
5. **Question**：
   - `Proceed with image file creation?` -> `[ Yes ]` `[ No ]`
6. **Symantec Ghost Progress**：
   - 实时进度条（0%–100%）、`Percent complete`、`Speed (MB/min)`、`MB copied`、`MB remaining`、`Time elapsed`、`Time remaining`、`Current file`（动态滚动真实感系统文件路径）、`Source`、`Destination`、`Compression`。
   - 若 Options 中开启 Span 且镜像超过分卷阈值，自动生成 `.GHO` + `.GHS` 分卷文件。
7. **完成对话框**：
   - `Image Creation Completed Successfully` -> `[ Continue ]`（返回主菜单；新建镜像立即写入虚拟文件系统，可供后续还原或校验）。

#### (2) Local → Partition → From Image
1. **Image file name to restore from**（经典打开文件框，仅允许选择 `.GHO` 文件）。
2. **Select source partition from image file**（列出所选 `.GHO` 内包含的分区表）。
3. **Select local destination drive by clicking on the drive number**。
4. **Select destination partition from Basic drive: N**（**原版校验**：不能还原到存放当前 `.GHO` 镜像文件所在的分区；若目标分区总容量小于源数据大小则给出经典容量不足报错）。
5. **Question**：`Proceed with partition restore? Destination partition will be permanently overwritten.` -> `[ Yes ]` `[ No ]`。
6. **Progress**（真实更新目标分区的卷标、文件系统类型、已用空间与文件树）。
7. **Clone Completed Successfully** -> `[ Reset Computer ]` / `[ Continue ]`（点击 `Reset Computer` 模拟短暂黑屏重启后回到 Ghost 启动界面）。

#### (3) Local → Disk → To Disk
1. 选择源磁盘 → 2. 选择目标磁盘（**原版校验**：源盘与目标盘不能相同）→ 3. **Destination Drive Details**（经典分区容量比例调整界面：展示 `Part`、`Type`、`New Size`、`Old Size`、`Data Size`，允许编辑 `New Size` 并校验总和不超过目标盘容量）→ 4. `Proceed with disk clone? Destination drive will be permanently overwritten.` → 5. Progress（将源盘完整分区结构复制到目标盘）→ 6. `Clone Completed Successfully` (`[ Reset Computer ]` / `[ Continue ]`)。

#### (4) Local → Disk → To Image
1. 选择源磁盘 → 2. 选择保存路径（禁止保存到源磁盘上的任何分区）→ 3. Compress Image (`No`/`Fast`/`High`) → 4. `Proceed with image file creation?` → 5. Progress → 6. `Image Creation Completed Successfully`。

#### (5) Local → Disk → From Image
1. 选择 `.GHO` 镜像（**原版校验**：若选中的是 Partition 镜像而非 Disk 镜像，弹出经典报错提示）→ 2. 选择目标磁盘（不能是存放该镜像的磁盘）→ 3. **Destination Drive Details**（可调目标分区大小）→ 4. `Proceed with disk restore? Destination drive will be permanently overwritten.` → 5. Progress → 6. `Clone Completed Successfully`。

#### (6) Local → Partition → To Partition
1. 选择源盘 → 2. 选择源分区 → 3. 选择目标盘 → 4. 选择目标分区（不可与源分区相同，且目标容量需足够）→ 5. `Proceed with partition clone? Destination partition will be permanently overwritten.` → 6. Progress → 7. `Clone Completed Successfully`。

#### (7) Local → Check → Image File / Disk
- **Image File**：选择 `.GHO` → `Proceed with Image File Integrity Check?` → Progress → `Image File passed Integrity Check` (`[ Continue ]`)。
- **Disk**：选择本地磁盘 → `Proceed with Disk Integrity Check?` → Progress → `Disk passed Integrity Check` (`[ Continue ]`)。

---

## 5. 默认教学虚拟硬件环境

程序启动时自动加载以下标准课堂实验环境（完全在内存中）：
- **Drive 1**：`81920 MB`（80 GB），`Basic`，`C/H/S: 10443 / 255 / 63`，`Virtual IDE Disk 0`
  - `1:1` Primary | ID `07` | `NTFS` | 卷标 `SYSTEM` | 容量 `30720 MB` | 已用 `12480 MB`（模拟操作系统盘）
  - `1:2` Logical | ID `07` | `NTFS` | 卷标 `DATA` | 容量 `30720 MB` | 已用 `4210 MB`（含 `GHOST\WINXP_C.GHO` 分区镜像示例）
  - `1:3` Logical | ID `07` | `NTFS` | 卷标 `BACKUP` | 容量 `20472 MB` | 已用 `1850 MB`（含 `DISK1_BAK.GHO` 整盘镜像示例）
- **Drive 2**：`40960 MB`（40 GB），`Basic`，`C/H/S: 5221 / 255 / 63`，`Virtual IDE Disk 1`
  - `2:1` Primary | ID `0C` | `FAT32` | 卷标 `NEWVOL` | 容量 `40952 MB` | 已用 `512 MB`（空余盘，方便练习整盘对拷与整盘备份）

---

## 6. 验收标准

1. **构建与测试**：`cargo build --release` 与 `cargo test` 全部通过，无编译错误。
2. **单元测试覆盖**：覆盖全部 7 个 Local 核心操作的状态机流转、错误拦截（源=目标、镜像保存在源分区、整盘还原误选分区镜像、容量不足）、Options 分卷联动、虚拟文件系统读写与重置。
3. **视觉与交互验证**：启动后显示 640×480 经典 Ghost 11.0.2 蓝底灰框界面与 About 框，无任何额外非 Ghost UI；鼠标和键盘均可完整走通备份、还原、对拷、校验、Options 与 Quit 流程。
