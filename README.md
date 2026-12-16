# VibeRemote

用游戏手柄遥控编程 Agent：按住 A 说话，B 同意，X 拒绝，摇杆滚动。每个键都能自己改。

| 系统 | 状态 |
| --- | --- |
| Windows 10 / 11 | 已实测，Xbox 协议手柄 |
| macOS | 已在真机上试用，可以使用 |
| Linux | 代码已写，尚未实测；Wayland 下模拟键盘和按软件切换配置受限 |

## 默认键位（Agent 模式）

| 手柄 | 动作 |
| --- | --- |
| 按住 A | 语音输入，松手结束 |
| B / Y | 同意 |
| X | 拒绝 |
| 左摇杆 | 滚动 |
| 十字键 | 方向键 |
| LB / RB | Shift+Tab / Tab |
| Start / Back | Enter / Esc |
| 按下右摇杆 | 暂停或恢复映射 |

每个键可以分别设置“按下”“按住”“双击”，也可以给不同软件设置不同的配置，切换软件时自动生效。

## 鼠标模式

在“设置 → 手柄模式”里选“鼠标模式”，整个手柄就是一只鼠标，在所有软件里用法都一样。上面的键位会保留，切回“Agent 模式”就恢复。

| 手柄 | 动作 |
| --- | --- |
| 左摇杆 / 右摇杆 | 移动指针 / 滚动 |
| A、RT | 左键，按住可以拖动 |
| B | 右键 |
| 按下左摇杆 | 中键 |
| Y / X | 同意 / 拒绝审批 |
| 按住 LT | 语音输入 |
| 十字键、LB、RB、Start、Back、按下右摇杆 | 和默认键位相同 |

指针和滚动的速度在设置里调，按键可以在“键位”页修改。Agent 模式的按键也能设成“鼠标点击”。

## 语音输入（Windows + 豆包输入法）

豆包会忽略模拟的快捷键，所以 VibeRemote 改为点击它工具栏上的麦克风按钮：

- 在豆包输入法设置里打开“展示工具栏”，并一直保持打开。
- 豆包以管理员身份运行，只有管理员程序才能点它。这一步由单独的小程序 `vibe-remote-voice` 完成，启动时 Windows 会询问一次。它只会开始和停止录音，主程序退出后马上结束。
- 在豆包 1.1.3.7 上测试通过。豆包改版后按钮位置如果变了，需要更新这里的适配。
- 如果一开麦克风电脑就卡死，检查杀毒软件的麦克风保护。卡巴斯基 21.27 的“网络摄像头和麦克风控制”出现过这种情况，关闭这一项后恢复正常。

其他输入法可以在设置里改成“按住快捷键”。

## 说话前自动选中输入框

开始录音前，如果当前窗口没有选中任何输入框，VibeRemote 会先选中主输入框（通常是最下面的那个，在 Word 里就是正文），不用再拿鼠标点。三个系统行为一致，可以在“设置 → 语音输入”里关掉。

- 已经选中了某个输入框时不会改动，所以想说进别的框，先选中它就行。
- 地址栏、搜索框和密码框不会被自动选中。
- 它依靠系统的无障碍接口。软件没有提供输入框信息，或者 1 秒内没找到时，会照常开始录音。
- macOS 用的是“辅助功能”权限，和模拟按键是同一项。Linux 上的 Electron 软件可能要加启动参数 `--force-renderer-accessibility`。

## Agent 审批

| Agent | 方式 | 窗口要在前台吗 | 系统 |
| --- | --- | --- | --- |
| Claude Code、Claude 桌面端 | 官方 hook `PermissionRequest` | 不用 | Windows、macOS、Linux |
| Codex | 官方 hook `PermissionRequest` | 不用 | Windows、macOS、Linux |
| Google Antigravity | 官方 hook `PreToolUse` | 不用 | Windows、macOS、Linux |
| DeepSeek Harness（`dsh`） | 原生插件，事件 `approval/request` | 不用 | Windows、macOS、Linux |
| Grok Bot | 按审批卡片上的按钮 | 要 | Windows、macOS、Linux（后两个尚未实测） |

前四种在“Agent 审批”页点“接入”。它们请求权限时，屏幕右上角会显示完整内容，按手柄就能答复。

- 软件没运行、手柄没连接、映射已暂停、最近没碰过手柄或等待超时，都会回到 Agent 自己的确认界面，**不会自动同意**。
- 接入只会在 Agent 的设置文件里增加一项，并留下备份；可以随时移除。Windows 上卸载软件时会自动移除，macOS 和 Linux 请先在软件里移除再删除。
- 没有审批在等待时，“同意”和“拒绝”默认什么也不做。可以在每个配置里指定按键，用于没有接口的软件。

**Antigravity** 每次使用工具前都会触发 hook，所以只把它通常会询问的操作发到手柄：在沙盒外运行命令、读写项目外的文件、使用 MCP 工具。它的“始终允许”列表和禁止规则照样有效。没有系统沙盒时（Windows 11 24H2 以前），每条命令都会发到手柄。访问网页的确认还是在 Antigravity 里点。

**DeepSeek Harness** 的 Claude Code 兼容桥不支持由 hook 放行，所以用的是它的原生插件。接入时会在 `~/.dsh/cordis.patch.yml` 末尾加一小段，并把插件放到 `~/.dsh/vibe-remote/`，对所有 profile 生效；正在运行的 DSH 可能要重启。只有 DSH 自己要询问的操作才会发到手柄，看不到具体内容的请求留给它自己的界面。依据 DSH 0.3.0-rc.3 的接口编写，还没有和真实的 DSH 会话一起测试；它仍是预览版，以后可能需要重新适配。

**Grok Bot** 没有开放审批接口。它在前台时，手柄通过系统的无障碍接口按下卡片上的“允许一次 / 允许”或“拒绝 / 跳过 / 暂不”，不会按“始终允许”。同时有多张卡片时不会动手，购买、发送之类文字不同的卡片也需要自己点。按钮文字依据 Grok Bot 1.11.3 的中文和英文界面。

- macOS：用的是“辅助功能”权限，和模拟按键是同一项。
- Linux：通过 AT-SPI，X11 和 Wayland 都可以。如果提示没有看到卡片，请给 Grok Bot 加上启动参数 `--force-renderer-accessibility`。

其他 Agent 可以使用[本地审批接口](docs/local-api.md)。

## 退出

关闭主窗口后，VibeRemote 默认留在系统托盘运行，手柄映射、语音和审批照常工作。左键点托盘图标，或再次运行软件，就能重新打开窗口。图标可能收在任务栏的“^”里。

要完全退出，请右键托盘图标选“退出”：松开所有按键，停止语音组件和审批服务，手柄恢复成普通手柄。软件不安装任何驱动。

想让关闭窗口就等于退出，可以在设置里关掉“关闭窗口后继续在托盘运行”。

配置保存在 `~/.vibe-remote/config.json`。

## macOS

安装包由 GitHub Actions 构建，分 Apple 芯片（aarch64）和 Intel（x64）两种。安装包没有经过 Apple 公证，第一次打开如果被拦下，请到“系统设置 → 隐私与安全性”里点“仍要打开”。自己构建：

```sh
xcode-select --install
# 另外安装 Node.js 22+、pnpm 和 Rust
pnpm install
pnpm tauri build --bundles app,dmg
```

- 第一次启动后，在“系统设置 → 隐私与安全性 → 辅助功能”里允许 VibeRemote，否则不能模拟按键。重新构建后可能要再允许一次。
- 语音默认是按住右 Option。请把输入法的语音快捷键设成一样的。
- 没有手柄震动。

## 开发

需要 Node.js 22+、pnpm、Rust，以及 [Tauri 的系统依赖](https://tauri.app/start/prerequisites/)。

```sh
pnpm install
pnpm tauri dev                      # 运行
pnpm dev                            # 只在浏览器里看界面，使用示例数据
pnpm test && cargo test --workspace # 测试
pnpm tauri build                    # 打包
```

推送和版本号一致的标签（例如 `v0.3.0`）后，GitHub Actions 会打包 Windows、Linux 和两种 macOS 版本，并上传到 Release。

- `crates/core`：手柄读取、映射、键鼠输出、语音、审批，不依赖界面
- `src-tauri`：桌面程序，以及审批和语音两个小程序
- `src`：界面
