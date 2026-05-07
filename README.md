# claw-code 本地部署与 DeepSeek（Anthropic 兼容）接入手记

本文梳理在本地部署 [claw-code](https://github.com/ultraworkers/claw-code)、接入 **DeepSeek v4**（通过官方 **Anthropic 兼容 API**）过程中遇到的问题、处理方式，以及为修复多工具轮次兼容性所做的代码侧改动与快照信息。

---

## 1. 背景与目标

- **目标**：在本地可编译、可运行 `claw` CLI，并通过环境变量将请求指向 DeepSeek 的 Anthropic 兼容端点，使用 `deepseek-v4-pro`（或文档中推荐的等价模型名）。
- **仓库**：以 `rust/` 为规范实现；主二进制为 `rusty-claude-cli` 包产出的 `claw`。

---

## 2. 环境准备与「如何跑起来」

### 2.1 现象与问题

| 问题 | 原因 | 处理 |
|------|------|------|
| `command not found: cargo` / `rustc` | 未安装 Rust 工具链 | 使用 [rustup](https://rustup.rs/) 安装 stable，并确保 `~/.cargo/bin` 在 `PATH` 中 |
| `no such file or directory: ./target/debug/claw` | 在错误目录查找二进制，或 `CARGO_TARGET_DIR` 被重定向到临时目录 | 在 `rust/` 下执行 `cargo build --workspace` 或 `cargo run -p rusty-claude-cli -- …`；以 `cargo run` 或明确 `target` 路径为准 |
| 仅持有 `Downloads/src` 下不完整 TS 快照 | 缺少模块、MCP 依赖、构建宏等，无法代表完整产品 | **改为克隆完整仓库**：`git clone https://github.com/ultraworkers/claw-code` |

### 2.2 推荐运行方式（摘要）

```bash
cd claw-code/rust
cargo build --workspace
# 设置密钥与 Base URL 后：
cargo run -p rusty-claude-cli -- prompt "say hello"
```

仓库内另有 `USAGE.md`、`rust/README.md` 可作为权威用法说明。

---

## 3. DeepSeek 接入：配置与认证

### 3.1 官方文档与端点

- DeepSeek 侧说明：**Anthropic API 兼容**指南（请求格式、鉴权方式等以官方为准）。  
  参考：[Anthropic API 兼容指南（DeepSeek）](https://api-docs.deepseek.com/guides/anthropic_api)

### 3.2 `.env` 中建议的配置形态（示例占位，勿提交真实密钥）

```bash
# DeepSeek via Anthropic-compatible API
ANTHROPIC_BASE_URL=https://api.deepseek.com/anthropic
ANTHROPIC_API_KEY=sk-你的密钥

ANTHROPIC_DEFAULT_HAIKU_MODEL=deepseek-v4-pro
ANTHROPIC_DEFAULT_OPUS_MODEL=deepseek-v4-pro
ANTHROPIC_DEFAULT_SONNET_MODEL=deepseek-v4-pro
ANTHROPIC_MODEL=deepseek-v4-pro

# 可选：超时、减少非必要流量、关闭遥测等
API_TIMEOUT_MS=3000000
CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
DISABLE_TELEMETRY=1
```

说明：`claw` 同时支持 `ANTHROPIC_API_KEY`（通常映射为 **`x-api-key`**）与 `ANTHROPIC_AUTH_TOKEN`（**Bearer**）。第三方兼容层往往与其中一种对齐；DeepSeek 文档与实测路径以 **API Key 模式** 为主。

### 3.3 问题：`401 Unauthorized`（认证失败）

| 现象 | 根因 | 解决方案 |
|------|------|----------|
| 返回 401，提示需在 `Authorization` 携带密钥等（不同厂商文案略有差异） | 使用了 **`ANTHROPIC_AUTH_TOKEN`（Bearer）**，而当前端点期望 **`ANTHROPIC_API_KEY`（x-api-key）**，或两者同时存在时优先级错误 | 对 DeepSeek Anthropic 兼容端：**优先使用 `ANTHROPIC_API_KEY`**，并与文档对齐 Base URL；若自定义 `run.sh` 加载 `.env`，在同时存在两种变量时 **优先保留 API_KEY 并取消 AUTH_TOKEN**，避免冲突 |

---

## 4. 多工具轮次：`400` 与「方案一」合并 Tool 消息

### 4.1 现象

- API 返回 **`400 Bad Request`**，错误类如 `invalid_request_error`。
- 典型文案：**`tool_use` ids were found without `tool_result` blocks immediately after** —— 即同一轮多个 `tool_use` 时，服务端要求**紧接着**的下一条消息里以符合其校验的方式带上所有对应 `tool_result`。

### 4.2 根因（与 Anthropic 官方差异）

- **Anthropic 官方**：对「多条仅含单个 `tool_result` 的连续 `user`/`tool` 消息」等形态相对宽松。
- **DeepSeek Anthropic 兼容层**：校验更严；`claw` 在会话里可能**逐条**追加多条「单块 `ToolResult`」的 Tool 角色消息，序列化后容易触发上述错误。

### 4.3 方案一（已实现）：合并相邻单块 `ToolResult`

**思路**：在**发往 API 之前**（`convert_messages` 路径），将连续的、角色为 **Tool**、且**恰好一个** `ToolResult` 块的多条消息，**合并为一条** Tool 消息，内含**多个** `ToolResult` 块。  
**不改变**会话持久化里 `push_message` 的逐条落盘逻辑，仅改变对外的请求视图。

| 项目 | 说明 |
|------|------|
| 新模块 | `rust/crates/runtime/src/anthropic_message_coalesce.rs` |
| 导出函数 | `coalesce_adjacent_tool_result_messages` |
| 注册 | `rust/crates/runtime/src/lib.rs`：`mod` + `pub use` |
| 调用点 | `rust/crates/rusty-claude-cli/src/main.rs` 中 `convert_messages` 开头先 coalesce |
| 调用点（子 agent） | `rust/crates/tools/src/lib.rs` 中同样调用，避免子 agent 路径漏修 |
| 测试 | runtime 内单元测试 + `rusty-claude-cli` 内 `converts_three_adjacent_tool_results_into_single_user_message` 等 |

**本地已执行验证（示例）**：

```bash
cargo build --workspace
cargo test -p runtime anthropic_message_coalesce
cargo test -p rusty-claude-cli converts_three_adjacent
cargo test -p rusty-claude-cli converts_tool_roundtrip
```

**端到端多工具压测（示例）**：

```bash
# 在仓库根若使用自定义 run.sh：需已 source .env 且密钥正确
./run.sh --allowedTools read,glob --output-format json prompt \
  "同时用 read_file 读取 rust/Cargo.toml、rust/README.md、../README.md 三个路径，各用一次工具，然后各用一句话概括内容。"
```

预期：`iterations` 正常推进，`tool_uses` / `tool_results` 成对出现，**无** `api_http_error` 或上述 400 文案。

更多由浅入深的复制即用压测样例（架构审计、`workspace-write`、分两步规避 400 等）见 [`complex-test-scenarios.md`](claw-code/docs/complex-test-scenarios.md)。

---

## 5. 版本快照（便于回退）

在引入「方案一」相关代码前，已在当时 **HEAD 提交 `cb56dc1`** 上打 **annotated tag**（便于 `git checkout` / `git reset` 回退）：

| 项 | 值 |
|----|-----|
| 标签名 | `snapshot/pre-anthropic-tool-result-coalesce` |
| 说明 | **未包含**当时尚未纳入版本控制的本地文件（如个人 `.env`、`run.sh` 等）；回退后需自行恢复环境配置 |

**回退示例**（只读检出）：

```bash
git checkout snapshot/pre-anthropic-tool-result-coalesce
```

**硬回退**（会丢弃该点之后的未提交改动，慎用）：

```bash
git reset --hard snapshot/pre-anthropic-tool-result-coalesce
```

**查看标签指向**：

```bash
git show snapshot/pre-anthropic-tool-result-coalesce
```

---

## 6. 可选：自定义 `run.sh` 时的注意点

若使用仓库根目录下的 `run.sh` 简化运行：

- `source ~/.cargo/env`（若使用 rustup 默认安装）。
- `set -a; source .env; set +a` 或等价方式加载环境变量。
- **认证冲突**：若同时存在 `ANTHROPIC_API_KEY` 与 `ANTHROPIC_AUTH_TOKEN`，对 DeepSeek 兼容路径应 **优先 API_KEY 并 unset AUTH_TOKEN**，避免错误头导致 401。

---

## 7. 早期「仅 TS 快照」路径中的问题（参考）

在仅拥有不完整 TypeScript 源码树时还曾遇到（与 **完整 Rust claw-code** 主路径不同，仅作记录）：

| 问题 | 处理方向 |
|------|----------|
| `command not found: bun` | 安装 [Bun](https://bun.sh/) 或改用 Node + 构建链路 |
| Node 无法直接运行 `.tsx` | 使用 Bun 或先编译 |
| `MACRO is not defined` | 需完整构建/宏注入，快照不足以单独跑通 |
| 缺包如 `emoji-regex`、`@modelcontextprotocol/sdk` | `package.json` + 安装依赖 |
| `@ant/claude-for-chrome-mcp` 不可用 | 改为动态 `require` + 捕获异常，缺省为空工具列表（仅本地快照 hack） |

**结论**：要以官方仓库 **`claw-code` + `rust/`** 为主进行本地部署。

---

## 8. 参考资料链接

| 说明 | URL |
|------|-----|
| claw-code 仓库 | https://github.com/ultraworkers/claw-code |
| DeepSeek — Anthropic API 兼容说明 | https://api-docs.deepseek.com/guides/anthropic_api |
| Rust 工具链 | https://rustup.rs/ |

---

## 9. 安全提醒

- **切勿**将真实 `ANTHROPIC_API_KEY` / `ANTHROPIC_AUTH_TOKEN` 提交到 Git。
- 将 `.env` 加入 `.gitignore`（若尚未忽略），对外分享文档时使用占位符密钥。

---

*文档为部署与排障过程整理，具体错误码与文案以各服务商当前 API 响应为准。*
