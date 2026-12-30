# Code Runner for Winc

在 Winc 终端里运行当前文件或选区，支持交互输入。这个项目参考 [VS Code Code Runner](https://marketplace.visualstudio.com/items?itemName=formulahendry.code-runner) 的操作方式，采用 Rust 和 Winc JSON-RPC 接口独立实现。

[中文使用说明](plugins/code-runner/README.zh-CN.md) · [English](plugins/code-runner/README.md) · [许可证](plugins/code-runner/LICENSE)

## 安装与使用

1. 从 [GitHub Releases](https://github.com/sorosunrain/winc-code-runner/releases/latest) 下载 `wp.plugin.winc.code-runner-<版本>.zip`，在 Winc 的「设置 → 插件 → 添加插件」中选择该文件。Winc 会联网下载并校验本机对应的程序，支持 macOS、Linux、Windows 的 ARM64 和 x64 架构。
2. 审阅权限后启用插件和终端模块，打开本地代码文件，点击标签栏的 ▶。也可在 macOS 按 Control + Option + R，在 Linux 和 Windows 按 Ctrl + Alt + F5。
3. 只想试一段代码时选中它再运行。再点 ▶ 或状态栏的「■ 停止」即可终止。运行结果留在终端中。

本插件的 ID 是 `wp.plugin.winc.code-runner`。它会以当前账户权限执行所选程序。仅运行可信代码，确认自定义命令后再按回车。插件不安装编译器、解释器或项目依赖。

## 编译和打包

需要 Rust、Python 3 和 Winc 0.4.0 或更新版本的 CLI。在此目录中执行以下命令。

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python3 scripts/package.py
python3 tests/smoke.py
```

打包脚本编译当前主机架构的程序，在 `plugins/code-runner/.winc-bin` 放置开发版，并生成独立的 `dist/wp.plugin.winc.code-runner-<版本>-<系统>-<架构>.zip`。这个本机安装包已包含程序，可离线安装。

测试用模拟宿主发送 Winc 消息，按插件返回的参数实际启动可用的语言工具。它只运行测试脚本生成的临时样例，缺少对应工具时仅检查参数。还验证多字节字符选区、未保存内容、命令确认、重复运行保护、停止请求、清理和远程文件拒绝。不会改变本机 Winc 的启用状态。

## 市场发布

[GitHub Actions](.github/workflows/build.yml) 从仓库源码构建六个程序包。下载同一次构建的产物后，用 `python3 scripts/pin_release.py dist/actions-<运行编号>` 将各 ZIP 的下载地址、字节数和 SHA-256 写入清单。运行 `winc plugin check plugins/code-runner` 和 `winc plugin pack plugins/code-runner -o dist/wp.plugin.winc.code-runner-<版本>.zip` 校验并生成通用安装包。

将清单提交到主分支，使用与清单一致的版本号打标签。发布时一并上传通用安装包与六个未经修改的程序包。`code-runner-<系统>-<架构>.zip` 供 Winc 自动获取，手动安装时应选用以 `wp.plugin.` 开头的 ZIP。

## 代码结构

- [main.rs](src/main.rs) 处理用户动作、编辑器快照、语言选择、命令确认、终端生命周期与状态栏。
- [commands.rs](src/commands.rs) 定义语言与工具映射，构建参数数组，负责 C、C++ 和 Rust 先编译再执行。
- [source.rs](src/source.rs) 按 Winc 的一基字符坐标处理主选区，管理临时源码和编译输出。
- [wire.rs](src/wire.rs) 处理 `Content-Length` 消息帧、请求响应和穿插发送的事件。

## 与 VS Code 版的差异

运行输出显示在 Winc 的交互式终端中。标签栏按钮使用固定图标，运行时兼作停止，另有临时状态栏入口。自定义命令按参数启动，支持独立文件变量，不隐式求值 Shell 管道。首行只识别内置解释器名称，不采纳额外参数。当前版本不提供调试器、SSH 执行或 VS Code 配置文件导入。
