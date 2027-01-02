# 代码运行器

在 Winc 中点击标签栏右侧的 ▶。有选区时只运行主选区，没有选区时运行整个文件。标准输入、输出和报错都在 Winc 终端中，支持交互输入。

## 操作

| 操作 | 入口 |
| --- | --- |
| 运行 | macOS 按 Control + Option + R，Windows 和 Linux 按 Ctrl + Alt + F5 |
| 停止 | 运行时再次点击 ▶、点击状态栏的「■ 停止」或按 Ctrl + Alt + M |
| 选择运行语言 | Ctrl + Alt + J |
| 自定义命令 | Ctrl + Alt + K |
| 忽略当前选区 | 右键选区，选择「运行整个文件」 |
| 运行磁盘上的文件 | 右键文件树中的文件或标签页，选择「运行代码」 |

Mac 键盘上的 Alt 对应 Option。若出现两个 ▶，可在本插件设置中隐藏运行按钮。一个 Winc 窗口同时只运行一个任务。程序结束后保留输出，默认下次成功启动时关闭上次已结束的终端。

## 语言和工具

只支持本机文件。启用 Winc 终端模块，并确保对应工具在 Winc 能找到的 PATH 中。插件不下载运行时。

- JavaScript 用 Node.js。TypeScript 依次尝试 tsx、Bun、ts-node 和支持类型擦除的 Node.js，TSX 和 JSX 使用 tsx 或 Bun。Windows 上请将 npm 全局目录或项目的 `node_modules/.bin` 加入 PATH。插件通过 Node.js 直接运行 tsx 和 ts-node 的 npm 入口脚本，跳过不完整的安装。
- Python 使用 python3，Windows 使用 python。Shell 根据后缀或首行选择 sh、bash、zsh。
- Java 使用 JDK 11 及以上的源码启动模式。Go 用 go run。C、C++ 和 Rust 分别需要 cc、c++、rustc，编译成功后在同一终端启动程序。
- 其他语言包括 Swift、Lua、Ruby、PHP、Perl、Dart 和 Kotlin 脚本。Windows 使用相应的原生可执行程序。

## 配置与限制

未保存的修改默认以临时副本运行。可在插件设置中打开「运行整份文件前保存修改」。选区作为独立程序运行，不继承未选中的变量、导入和执行状态。需要完整入口的语言仍需提供入口。

「自定义运行命令」接收 JSON 对象。依次匹配完整文件名、文件名模式、带点扩展名、语言 ID。匹配后会显示可编辑的确认框。

```json
{
  "python": ["python3", "-u", "$fullFileName"],
  "*.test.js": ["node", "--test", "$fullFileName"],
  ".ts": ["bun", "run", "$fullFileName"]
}
```

支持独立参数 `$fullFileName`、`$fileName`、`$fileNameWithoutExt`、`$dir`、`$dirWithoutTrailingSlash` 和 `$workspaceRoot`。没有文件变量时自动追加完整路径。命令按参数直接启动，不自动交给 Shell 展开，不支持管道和 &&。含空格的路径建议使用 JSON 参数数组。

## 权限和数据

插件会以当前账户身份启动本地程序。单独打开工作区外的文件需要文件权限，切换语言和自定义命令需要程序启动权限。仅执行你信任的代码和命令，运行的程序可访问该账户的文件和网络。

插件在你发起运行时读取编辑器内容或指定文件。选区和缓冲区临时文件优先放在源文件旁，以便相对导入，无法写入时使用私有临时目录。未命名文件没有工作区时，每次运行都会创建私有目录，同时用作脚本目录和终端工作目录。编译产物也放在私有临时目录。正常结束、停止或启动失败时清理，进程被强制终止后可能留下临时文件。插件本身不联网，不发送遥测数据，编辑器终端和外部程序可能保留输出或缓存。
