# Code Runner for Winc

Run a local file or the primary selection in a native Winc terminal. Enable the terminal module and install the interpreter or compiler needed by your language. The program can read standard input. Running a selection starts a separate program.

Click ▶ on the tab bar to start. Click it again or use **■ Stop** in the status bar to stop the current program. Only one task runs at a time per window. To run an entire file even with a selection, use the selection menu. File tree and tab menus use the file on disk.

| Action | Shortcut |
| --- | --- |
| Run | Control + Option + R on macOS, Ctrl + Alt + F5 on Linux and Windows |
| Stop | Ctrl + Alt + M |
| Pick a language | Ctrl + Alt + J |
| Enter a custom command | Ctrl + Alt + K |

The built-in runners cover JavaScript, TypeScript, JSX/TSX, Python, Shell, Go, Java (JDK 11+), C, C++, Rust, Swift, Lua, Ruby, PHP, Perl, Dart and Kotlin scripts. TypeScript tries tsx, Bun, ts-node and then a Node.js version with type stripping. C and C++ use cc and c++. Language tools must be available on PATH.

On Windows, the runner uses native executables or passes the npm entry script for tsx or ts-node directly to Node.js. Add the global npm directory or your project's `node_modules/.bin` to PATH. An incomplete npm installation is skipped. JSX and TSX require tsx or Bun.

Configure the working directory, saving, selection handling and terminal reuse in plugin settings. The executor map accepts filenames, globs, extensions and language IDs, such as `{"*.test.js":["node","--test","$fullFileName"]}`. Mapped commands require confirmation. Use file variables as separate arguments. The runner does not evaluate shell pipelines.

## Access and privacy

The plugin requests file access for editor text, standalone files and working directories outside a workspace. Process access allows your chosen interpreters, compilers and custom commands. Run trusted code only. Programs run with your account's privileges.

Modified buffers and selections run from temporary files, normally next to the source for relative imports. Without a file path or workspace, each run gets a private temporary directory for both the script and the terminal's working directory. You can opt in to saving whole files through Winc. Binaries are built in a temporary directory. Temporary files are removed on normal exit, cancellation or launch failure. A forced crash can leave files behind. The plugin makes no network requests and records no analytics. External tools may use the network or their own caches.
