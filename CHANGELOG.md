# 更新日志

本文件记录各版本面向用户的变化，格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)。0.14.0 之前的版本见 [GitHub Releases](https://github.com/sshwy/pku3b/releases)。

## [未发布]

### 新增

- 作业：支持重新提交已经提交过的作业（需要教学网允许多次尝试），提交前会要求确认，`-y` 跳过确认 ([#93](https://github.com/sshwy/pku3b/pull/93))
- 作业：`a sb` 支持一次提交多个文件 ([#98](https://github.com/sshwy/pku3b/pull/98))

### 修复

- IAAA 限频（E21）时如实报告错误，而不是报缺少 `authenMode` 字段 ([#94](https://github.com/sshwy/pku3b/pull/94))
- IAAA OAuth 登录失败时报告 IAAA 返回的错误（如密码错误），而不是笼统的 `oauth login not success` ([#100](https://github.com/sshwy/pku3b/pull/100))
- 教学网主页的课程栏目里出现不是课程的链接时，不再导致课程列表失败 ([#101](https://github.com/sshwy/pku3b/pull/101))
- 选课网名额显示为「限数/已选/候补」时也能正确判断是否已满 ([#102](https://github.com/sshwy/pku3b/pull/102))
- TT 识图返回错误时报告其错误信息，而不是报解析失败 ([#103](https://github.com/sshwy/pku3b/pull/103))
- 下载文件时清洗服务端给出的文件名，避免非法字符或路径分隔符导致保存失败 ([#104](https://github.com/sshwy/pku3b/pull/104))
- 课程内容页不再把描述里粘贴的页面 HTML 当成条目，也不再把文件、作业等条目当成文件夹重复请求，`cc ls`、`a ls` 明显变快；识别「Web 链接」「图像」两种条目 ([#108](https://github.com/sshwy/pku3b/pull/108))
- 自动选课：补退选列表超过 9 页时也能读到全部页面，此前只读总页数的第一位数字 ([#109](https://github.com/sshwy/pku3b/pull/109))
- 自动选课：验证码连续识别错误 5 次后放弃这一轮；登录被拒（如 E21 限频、密码错误）、课程不在补退选列表等重试无效的错误连续 3 轮出现时停止并发送 Bark 通知，不再无限重试 ([#117](https://github.com/sshwy/pku3b/pull/117))
- 课程回放：支持带显式 IV 和未加密分片的 HLS 回放，不再报错或崩溃 ([#110](https://github.com/sshwy/pku3b/pull/110))；缓存的分片解密失败时重新下载 ([#76](https://github.com/sshwy/pku3b/pull/76))，缓存的密钥损坏时重新下载密钥 ([#122](https://github.com/sshwy/pku3b/pull/122))
- `cc down` 在会话过期等情况下报错，而不是崩溃 ([#111](https://github.com/sshwy/pku3b/pull/111))
- 解析回放跳转地址时按完整参数名匹配 ([#112](https://github.com/sshwy/pku3b/pull/112))
- 截止时间「上午12点」按零点计算，此前被当成中午 ([#113](https://github.com/sshwy/pku3b/pull/113))
- 缓存改为原子写入，中断时不会留下损坏的缓存 ([#75](https://github.com/sshwy/pku3b/pull/75))；写入失败时清理临时文件 ([#120](https://github.com/sshwy/pku3b/pull/120))
- 保存登录会话失败时只给出警告，不再中断命令 ([#97](https://github.com/sshwy/pku3b/pull/97))
- 切换用户名后不再复用上一个账号的会话（会话按用户名分开保存，升级后每个账号需要重新登录一次）([#97](https://github.com/sshwy/pku3b/pull/97))
- `init` 只替换学号和密码，保留 TT 识图、Bark、补选列表和 keyring 设置；输入密码不再回显 ([#115](https://github.com/sshwy/pku3b/pull/115))
- 单个课程内容页加载失败时，不再丢掉同批其它页面的内容；结果不完整时给出提示且不写缓存 ([#116](https://github.com/sshwy/pku3b/pull/116))

### 优化

- 教学网登录时不再重复请求主页与 `isMobileAuthen` ([#90](https://github.com/sshwy/pku3b/pull/90))
- 门户登录时不再重复请求 `isMobileAuthen` ([#92](https://github.com/sshwy/pku3b/pull/92))

### 安全

- TT 识图请求改用 HTTPS，不再明文发送账号密码 ([#99](https://github.com/sshwy/pku3b/pull/99))
- 诊断日志中的认证凭据做脱敏处理 ([#89](https://github.com/sshwy/pku3b/pull/89))
- 配置文件与会话文件在 Unix 上只允许当前用户读写（0600）([#114](https://github.com/sshwy/pku3b/pull/114))
- 论文库登录 token 不再写入诊断日志 ([#120](https://github.com/sshwy/pku3b/pull/120))
- 删除旧版本所有账号共用的会话文件 `ua.json`，其中可能仍有有效 cookie ([#121](https://github.com/sshwy/pku3b/pull/121))

## [0.16.2] - 2026-11-17

### 修复

- IAAA 登录时按网页端做法用公钥加密密码，修复 IAAA 不再接受明文密码导致的登录失败 ([#86](https://github.com/sshwy/pku3b/pull/86))
- 支持下载直链 MP4 形式的课程回放 ([#85](https://github.com/sshwy/pku3b/pull/85))

### 优化

- 已保存的教学网会话有效时，跳过 OTP 预检 ([#86](https://github.com/sshwy/pku3b/pull/86))

## [0.16.1] - 2026-09-09

### 修复

- 选课网登录流程中保留重定向，修复登录失败 ([#82](https://github.com/sshwy/pku3b/pull/82))

## [0.16.0] - 2026-07-17

### 新增

- 助教功能 `pku3b ta`：查看批改组、下载作业提交、批量登分 ([#77](https://github.com/sshwy/pku3b/pull/77)、[#79](https://github.com/sshwy/pku3b/pull/79))
- 全局参数 `--cache-dir` 与环境变量 `PKU3B_CACHE_DIR`，用于指定缓存目录 ([#70](https://github.com/sshwy/pku3b/pull/70))

## [0.15.0] - 2026-06-22

### 新增

- 全局参数 `--config` 与环境变量 `PKU3B_CONFIG`，用于指定配置文件路径 ([#68](https://github.com/sshwy/pku3b/pull/68))
- `keyring` feature：可将密码等敏感信息保存在系统钥匙串中 ([#69](https://github.com/sshwy/pku3b/pull/69))

### 修复

- 修复 `cargo install` 时 `indicatif` 版本冲突导致的编译失败 ([#67](https://github.com/sshwy/pku3b/pull/67))

## [0.14.0] - 2026-05-29

### 新增

- 课程内容列表与下载 `pku3b cc` ([#64](https://github.com/sshwy/pku3b/pull/64))

[未发布]: https://github.com/sshwy/pku3b/compare/0.16.2...HEAD
[0.16.2]: https://github.com/sshwy/pku3b/compare/0.16.1...0.16.2
[0.16.1]: https://github.com/sshwy/pku3b/compare/0.16.0...0.16.1
[0.16.0]: https://github.com/sshwy/pku3b/compare/0.15.0...0.16.0
[0.15.0]: https://github.com/sshwy/pku3b/compare/0.14.0...0.15.0
[0.14.0]: https://github.com/sshwy/pku3b/compare/0.13.0...0.14.0
