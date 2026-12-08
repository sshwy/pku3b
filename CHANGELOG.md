# 更新日志

本文件由 [git-cliff](https://git-cliff.org) 根据 commit 信息生成（`git cliff -o CHANGELOG.md`），请勿手动编辑。

## [0.17.0] - 2026-12-08

### 🚀 Features

- *(assignment)* Allow resubmitting already submitted assignments
- *(assignment)* Submit several files in one attempt
- *(assignment)* 下载本人已提交的附件
- *(video)* Download HLS segments in parallel

### 🐛 Bug Fixes

- *(iaaa)* Report IAAA errors from isMobileAuthen instead of a missing-field parse error
- *(assignment)* Re-check the current attempt before resubmitting
- *(ttshitu)* Send captcha recognition requests over HTTPS
- *(iaaa)* Report OAuth login errors as OAuthLoginError
- *(blackboard)* Skip non-course links instead of failing the course list
- *(syllabus)* Accept the 限数/已选/候补 status format
- *(ttshitu)* Report the API error message instead of a parse error
- Sanitize server-provided names before using them as file names
- *(blackboard)* Parse only top-level content items and follow only folder links
- *(syllabus)* Read multi-digit supplement page counts
- *(video)* Accept explicit IVs and unencrypted HLS segments
- *(blackboard)* Report a missing file redirect instead of panicking
- *(qs)* Match whole query keys
- *(blackboard)* Read 上午12 deadlines as midnight
- *(cache)* Write entries atomically
- Redact authentication secrets from diagnostic logs
- *(blackboard)* Keep going when saving the login session fails
- *(cli)* Keep a separate saved login session per username
- *(video)* Refresh cached segment on decrypt failure
- Write config and session cookie files with owner-only permissions
- *(cli)* Keep other settings on `init` and hide password input
- *(blackboard)* Keep other content pages when one fails to load
- *(cache)* Remove the temporary file when an atomic write fails
- *(thesis-lib)* Stop logging the login token
- *(video)* Drop an unused import without video-download and reword a log
- *(video)* Refresh a corrupted cached key, not just the segment
- *(cli)* Delete the legacy shared session file
- *(syllabus)* Bound retries in the auto-elective loop
- *(iaaa)* Send the public key version when logging in

### 📚 Documentation

- Add issue templates
- *(readme)* Add an FAQ section and update install instructions
- *(utils)* Correct the reason write_private truncates late
- Add a contributing guide
- Add a changelog
- Generate the changelog with git-cliff

### ⚡ Performance

- *(cli)* Avoid duplicate homepage and isMobileAuthen requests during blackboard login
- *(portal)* Avoid duplicate isMobileAuthen request during portal login

### ⚙️ Miscellaneous Tasks

- Build, lint and test on every pull request
- *(version)* Bump to 0.17.0

## [0.16.2] - 2026-11-17

### 🐛 Bug Fixes

- *(video)* Download direct MP4 replay sources
- *(iaaa)* Encrypt password with IAAA public key for all OAuth logins

### ⚡ Performance

- *(cli)* Skip IAAA OTP pre-check when the saved blackboard session is valid

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.16.2

## [0.16.1] - 2026-09-09

### 🐛 Bug Fixes

- *(syllabus)* Follow dual-degree SSO redirects in a loop
- *(syllabus)* Abort when course-selection category error is shown
- *(syllabus)* Preserve redirects for login flow

### 📚 Documentation

- *(readme)* Note maintenance status and AI contribution policy
- *(readme)* Add contributors section

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.16.1

## [0.16.0] - 2026-07-17

### 🚀 Features

- *(cli)* Allow overriding cache directory
- Add TA command with batch grading support and enhance blackboard API
- Show course name and term in course selection prompt
- Add --course/-c flag to skip interactive course selection
- Add -s/-S for direct non-interactive grading + default to ungraded only on download
- -s without -S prompts interactively for score
- Add -i/--id flag for specifying assignment by number
- -S without -s enables batch grading for entire group
- Add confirmation prompt for batch grading (-S without -s)
- Add confirmation prompt for --all-hw download
- Add -s/--student to ta hw down (overrides -g)

### 🐛 Bug Fixes

- Download to user Downloads folder instead of current directory
- Ta hw ls now respects cfg.ta_group_id for filtering
- Clear spinner before interactive course selection
- Add expand=course to user courses API to populate course names
- Skip group resolution when using -s for direct grading
- Show reconciled_score as current, fallback to provisional

### 📚 Documentation

- *(readme)* Document cache directory override
- Add TA command documentation to README and update CLI description
- Update README for current TA command set

### 🚜 Refactor

- Remove post_fresh, use regular post for save_grade
- Address review feedback
- Remove ta hw review command
- Remove ta_course_id/ta_group_id from config
- Remove --recheck flag
- Remove -A from ta hw grade, always grade all attempts

### 🎨 Styling

- Apply cargo fmt

### ⚙️ Miscellaneous Tasks

- *(cache)* Keep cache-dir PR focused
- Remove dead code and suppress serde field warnings
- Remove unused serde fields and structs
- Remove all #[allow(dead_code)] annotations
- Cargo clippy
- *(version)* Bump to 0.16.0

## [0.15.0] - 2026-06-22

### 🚀 Features

- *(cli)* Allow overriding config path
- *(config)* Support keyring secret storage

### 🐛 Bug Fixes

- Align indicatif with log bridge
- *(config)* Refine keyring error handling

### 📚 Documentation

- *(readme)* Document config path override
- *(readme)* Document keyring secret backend

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.15.0

## [0.14.0] - 2026-05-29

### 🚀 Features

- *(cli)* Integrate progress-aware logging with MultiProgress
- *(cli)* Add course content list command
- *(blackboard)* Include audio links in course content attachments
- *(cli)* Add course content attachment download command
- *(course-content)* Download File items with stable course:content id

### 📚 Documentation

- *(cli)* Expand course-content list and download help
- *(readme)* Add course-content to command list

### 🚜 Refactor

- *(assignment)* Call list/download/submit directly in run
- *(blackboard)* Reuse extract_redirect_url for attachment downloads
- *(blackboard)* Move attachment download to Client
- *(cli)* Shorten internal handler names in bark, thesis, ttshitu
- *(grades)* Move gradebook fetching to Blackboard API
- *(blackboard)* Extract video API into video submodule
- *(cli)* Unify MultiProgress through CommandCtx
- *(cli)* Unify CommandCtx entry across all subcommands
- *(api)* Move module declarations to top of mod.rs

### ⚙️ Miscellaneous Tasks

- *(cargo)* Update package description
- Cargo clippy
- *(version)* Bump to 0.14.0

## [0.13.0] - 2026-05-16

### 🚀 Features

- Add grades command for viewing course grades

### 🐛 Bug Fixes

- 终端输出格式与项目风格一致，默认只显示当前学期
- Handle course titles without ':' or '(' gracefully

### 📚 Documentation

- README 添加 grades 命令说明

### 🎨 Styling

- Cargo fmt 格式化

### ⚙️ Miscellaneous Tasks

- Add MIT License to the project
- Update readme
- Update deps
- *(version)* Bump to 0.13.0

## [0.12.1] - 2026-04-21

### 🐛 Bug Fixes

- *(api)* Follow redirects during blackboard SSO login
- Create cookie cache directories before saving sessions
- Switch cyper to native-tls for Blackboard access

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.12.1

## [0.12.0] - 2026-04-17

### 🚀 Features

- *(low_level)* Add dedicated IAAA auth module
- *(http)* Add persistable cookie-aware client wrapper
- *(api)* Introduce ClientBuilder-based construction
- *(blackboard)* Persist and reuse login session cookies
- *(auth)* Add OTP support to IAAA OAuth login
- *(cli)* Make coursetable a proper command with optional OTP flag
- *(cli)* Support OTP login for blackboard-based commands

### 🐛 Bug Fixes

- Filter non-course titles to avoid interference from 'My Organization'

### 🚜 Refactor

- *(low_level)* Deduplicate redirect Location header extraction

### ⚙️ Miscellaneous Tasks

- Clippy
- *(version)* Bump to 0.12.0

## [0.11.0] - 2026-04-06

### 🚀 Features

- *(schedule)* Add personal course table command
- Add course announcement command
- Add IAAA SSO login with JSEncrypt-compatible RSA password encryption
- *(thesis-lib)* Complete CAS login and add simple search API
- *(thesislib)* Add DRM view low level call
- *(pdf)* Add optional JPEG-to-PDF builder
- *(thesislib)* Add low-level DRM PDF index and page clients
- *(thesislib)* Add thesis library CLI and DRM PDF download path
- *(thesislib)* Parallel page downloads and in-memory PDF assembly

### 🐛 Bug Fixes

- *(api)* Handle OAuth login error responses in token parsing
- *(api)* Preflight IAAA mobile auth before blackboard and portal login

### 📚 Documentation

- Update README with schedule command
- Update README with notice command

### 🚜 Refactor

- *(coursetable)* Address review feedback
- *(announcement)* Unify notice naming
- *(thesislib)* Update download command description

### ⚙️ Miscellaneous Tasks

- *(rust)* Add rustfmt check for pull requests
- *(version)* Bump to 0.11.0

## [0.10.3] - 2026-04-01

### 🐛 Bug Fixes

- *(blackboard)* Improve error handling in CourseContentData from_element method
- Fix current-semester-courses not detected bug

### 📚 Documentation

- Update README with usage tips

### 🚜 Refactor

- Remove unused variable in launch_autoelective function
- *(api)* Extract blackboard domain types into a dedicated module
- *(api)* Extract syllabus domain into a dedicated module
- *(api)* Move MIME type helper into blackboard module
- *(cli)* Move assignment command definitions into cmd_assignment module
- *(cli)* Move syllabus command definitions into cmd_syllabus module
- *(cli)* Move video command definitions into cmd_video module
- *(cli)* Move bark command definitions into cmd_bark module
- *(cli)* Move ttshitu command definitions into cmd_ttshitu module
- *(api)* Change download_artifact_ttl method to return owned Duration

### ⚙️ Miscellaneous Tasks

- Add #[cfg(feature)] attr for video download utilities
- Format code
- Clean up Cargo.lock and Cargo.toml by removing unused dependencies
- Update .gitignore to include cache and .DS_Store files
- Update deps
- *(version)* Bump to 0.10.3

## [0.10.2] - 2026-03-01

### 🐛 Bug Fixes

- Autoelect & linux build
- Add delay message and sleep in autoelective loop

### ⚙️ Miscellaneous Tasks

- Cargo clippy
- *(version)* Bump to 0.10.2

## [0.10.1] - 2026-01-30

### 🐛 Bug Fixes

- Rewrite course retrieval logic by scanning portlets and logging course counts

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.10.1

## [0.10.0] - 2025-09-11

### 🚀 Features

- Add output directory option to video download command
- Add Bark notification feature
- Remove the code related to the course selection startup failure notification
- Make bark an optional feature

### 🐛 Bug Fixes

- Retry when got mp4 video url

### ⚙️ Miscellaneous Tasks

- Cargo clippy
- Update deps
- *(version)* Bump to 0.10.0

## [0.9.2] - 2025-09-09

### 🚀 Features

- Enhance syllabus API to return both total pages and elected courses, improving course selection functionality

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.9.2

## [0.9.1] - 2025-09-08

### 🚀 Features

- Enhance ttshitu command structure and update initialization prompts
- Add timestamp to course count display in autoelective launch
- Add dual degree support to syllabus login and commands
- Extract course selection loop into a separate async function for improved readability and error handling

### 📚 Documentation

- Update readme

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.9.1

## [0.9.0] - 2025-09-07

### 🚀 Features

- Add support for election results display of syllabus
- Add ttshitu functionality
- Add more syllabus functionalities
- Add cache control header to supply cancel and results page requests
- Add course selection logic based on availability status

### 🐛 Bug Fixes

- Remove JavaScript in assignment description
- Fix column name mismatch
- Fix compile error

### 📚 Documentation

- Update README

### 🚜 Refactor

- Refactor low_level module and add low_level::blackboard module for clarity
- Simplify oauth_login response handling to return token directly

### ⚙️ Miscellaneous Tasks

- Bump to 0.8.1
- Update deps
- Cargo clippy
- Add auto elective and ttshitu features
- *(version)* Bump to 0.9.0

## [0.8.1] - 2025-06-03

### 📚 Documentation

- Update readme

### ⚙️ Miscellaneous Tasks

- Remove unused deps
- Update deps
- Update deps
- Update deps

## [0.8.0] - 2025-03-31

### 🚀 Features

- Support interactive assignment download
- Support interactive assignment submit

### 📚 Documentation

- Update readme

### 🚜 Refactor

- Refactor assignment fetching and downloading logic

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.8.0

## [0.7.0] - 2025-03-28

### 🚀 Features

- Optimize assignment fetching
- Add support for previous semester courses

### 📚 Documentation

- Update readme

### ⚙️ Miscellaneous Tasks

- Update deps
- *(version)* Bump to 0.7.0

## [0.6.0] - 2025-03-19

### 🚀 Features

- More robust assignment fetching

### 📚 Documentation

- Update readme
- Update readme

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.6.0

## [0.5.1] - 2025-03-17

### 🐛 Bug Fixes

- Ignore assignments with no title

## [0.5.0] - 2025-03-16

### 🚀 Features

- Improve assignment ls layout & sort assignments by ddl
- Display ddl < 1day in red color

### 📚 Documentation

- Update readme

### 🚜 Refactor

- Harness arg_required_else_help
- Impl. more robust 课堂实录 fetcher

### ⚙️ Miscellaneous Tasks

- Update deps
- *(version)* Bump to 0.5.0

## [0.4.2] - 2025-03-12

### 🚀 Features

- Display more build info in via --version option

### 🐛 Bug Fixes

- Fix the bug of `pku3b init` on windows (#1)

### 📚 Documentation

- Add macos installation guide
- Update readme

### 🚜 Refactor

- Extract http request logics to LowLevelClient
- Merge duplicated logics

### ⚙️ Miscellaneous Tasks

- Add windows installation script
- Rename files
- Cargo clippy
- *(version)* Bump to 0.4.2

## [0.4.1] - 2025-03-10

### 🐛 Bug Fixes

- Fix windows compilation

### 📚 Documentation

- Update readme
- Update readme (add windows setup guide)

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.4.1

## [0.4.0] - 2025-03-10

### 🚀 Features

- Add human-friendly outputs for assignment handout submission

### 🐛 Bug Fixes

- Fix 课堂实录 not found
- Fix the bug of failing to upload large files to assignment

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.4.0
- Cargo clippy
- Add release build workflow for windows, linux and osx platforms
- Make it triggerable manually

## [0.3.1] - 2025-03-10

### 🚀 Features

- Add -f option for the video command
- Support assignment attachments download
- Support assignment handout submit

### 🐛 Bug Fixes

- Fix handling of empty assignment deadline

### 📚 Documentation

- Add demo gif
- Add more demos

### 🚜 Refactor

- Extract compilcate cli commands to files

### ⚙️ Miscellaneous Tasks

- Update profile for release compilation
- *(version)* Bump to 0.3.1
- Exclude assets from cargo publish

## [0.3.0] - 2025-03-09

### 🚀 Features

- Add command for cache mangement

### 🐛 Bug Fixes

- Fix the bug of vague error message when login failed

### 📚 Documentation

- Update readme
- Update readme

### 🚜 Refactor

- Apply some minor refactorings

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.3.0

## [0.2.0] - 2025-03-08

### 🚀 Features

- Add clean command
- Add mod qs for simple query string parsing
- Impl. basic segment download and decryption for course videos
- Emit logs
- Separate log outputs and ordinary outputs
- Refactor cli & impl video info display
- Display progress bar when fetching data
- Display video id (hash tag)
- Support m3u8 download and decryption (output to ts files)
- Support video download (require ffmpeg)

### 🐛 Bug Fixes

- Filter out assignment answers
- Fix the bug that cache dir is removed when it is not exist
- Disable cache for video downloading; also fix video id calculation

### 📚 Documentation

- Update readme and cli docstring

### 🚜 Refactor

- Extract course assignments printing logic to a separate function
- Flatten object model
- Display prettier debug info
- Asynchronize io operations

### ⚙️ Miscellaneous Tasks

- *(version)* Bump to 0.1.1
- Cargo clippy
- *(version)* Bump to 0.2.0

## [0.1.0] - 2025-03-06

### 🚀 Features

- Init project
- Terminal pretty print
- Add --all option for fetch command
- Enhance config command

### 📚 Documentation

- Add readme

### ⚙️ Miscellaneous Tasks

- Use cargo features prune to remove unused features

<!-- generated by git-cliff -->

