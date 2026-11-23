# 参与贡献

欢迎提交 issue 和 PR。下面是一些约定，帮助你的改动更快被合并。

## 开发

需要 Rust stable 工具链（本项目使用 edition 2024）。

```bash
cargo build
cargo run -- a ls          # 运行本地构建的版本
RUST_LOG=info cargo run -- a ls
```

可选功能通过 cargo feature 控制，默认启用 `video-download`、`autoelect`、`bark`、`thesislib-pdf`；`keyring` 需要手动启用（`cargo build --features keyring`）。改动涉及某个 feature 时，请顺便确认关掉它也能编译（如 `cargo build --no-default-features`）。

提交 PR 前请运行：

```bash
cargo fmt --all
cargo clippy --all-targets
cargo test
```

CI 会在 Linux、macOS、Windows 上运行 build、clippy 与 test。需要真实账号才能跑的测试请标记 `#[ignore]`。

## 约定

- **命令行接口保持向后兼容**：已有的命令、参数和输出格式不要随意改动，除非有充分理由，并在 PR 中说明。
- **尽量不引入新依赖**：确实需要时，选择成熟可靠、构建成本低的库。本项目定位是轻量的基础工具。
- **代码风格与现有代码保持一致**。
- 教学网等网站的页面解析很容易因为页面变化而出错：
  - 尽量把解析逻辑写成不依赖网络的函数，并用 HTML 片段写单元测试；
  - 单条数据解析失败时优先跳过并打 warn，而不是让整条命令失败；
  - 在 PR 中说明实测情况（例如在什么类型的课程、页面上验证过）。
- 不要在代码、测试数据、日志或 PR 中包含真实的密码、token、cookie 或他人的个人信息。

## Commit 与 PR

- Commit message 使用 [Conventional Commits](https://www.conventionalcommits.org/) 格式，例如 `fix(iaaa): ...`、`feat(assignment): ...`、`docs: ...`。
- 一个 PR 只做一件事，方便审查和回退。
- PR 描述中说明改了什么、为什么改、如何验证。
