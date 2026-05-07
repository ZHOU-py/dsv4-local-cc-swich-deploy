# claw 复杂测试样例（可直接复制）

以下命令假定你在 **`claw-code` 仓库根目录**，且已通过 **`./run.sh`**（或等价方式）加载 `.env` 中的 `ANTHROPIC_*` 等配置。按需从「中等复杂」到「很重」任选一条执行。

---

## 1）多文件阅读 + 结构化输出（偏稳，少触发 bash）

适合验证 **read/glob + JSON 输出**，对 shell 依赖少。

```bash
./run.sh --allowedTools read,glob --output-format json prompt \
"请只做只读分析，不要执行 bash/shell。
1) 用 glob 找到 rust/crates 下所有 Cargo.toml
2) 读取 rust/Cargo.toml 和 rust/README.md（若存在）
3) 输出 JSON：{ \"crates\": [ {\"name\": \"...\", \"path\": \"...\"} ], \"workspace_members_hint\": \"...\", \"risks\": [\"...\"] }"
```

---

## 2）仓库级「架构 + 风险」审计（会多用工具，更接近真实压力）

默认允许的工具集更宽，轮次与工具调用更多，适合压测 **DeepSeek 等多工具兼容性** 与长上下文。

```bash
./run.sh prompt \
"你是资深 Rust 维护者。目标：评估 ultraworkers/claw-code 的可维护性与发布风险。
要求：
- 先给出调查计划（3-8 步），再执行。
- 重点阅读：rust/README.md、rust/Cargo.toml、PARITY.md（仓库根）、USAGE.md（仓库根）
- 结合 rust/crates/*/Cargo.toml 的依赖与 feature，指出：模块边界、测试覆盖信号、潜在安全风险点（网络/密钥/子进程/文件系统）、以及你最担心的 5 个回归点。
- 最后输出：Executive summary（10 行内）+ Detailed findings（分条）+ 建议的下一步 PR 拆分（3-5 个 PR，每个 PR 的目标与范围）。"
```

---

## 3）「改代码」类复杂任务（最容易触发 tool 链）

易触发 **读 → 搜 → 写 → 测** 的长工具链；若第三方 Anthropic 兼容层再次出现 **`tool_use` / `tool_result` 相关 400**，可先改为**只读调研**（见下文「分两步跑」）。

```bash
./run.sh --permission-mode workspace-write prompt \
"在不破坏现有行为的前提下，为 rust/crates/rusty-claude-cli 增加一个隐藏调试开关：
- 通过环境变量 CLAW_DEBUG_HTTP=1 时，打印每次对外 HTTP 请求的 method+url（不要打印 body，不要打印 key）
- 默认关闭；并补充最小测试或至少给出可运行验证步骤
请给出具体 patch 思路前先读相关代码，再实施。"
```

### 若第 3 条又出现 `tool_use` 缺 `tool_result` 的 400：分两步跑更稳

**第一步**（只调研，限制工具）：

```bash
./run.sh --allowedTools read,glob prompt \
"只调研并列出：为 rusty-claude-cli 增加 CLAW_DEBUG_HTTP=1（仅打印 method+url，不打印 body/key）需要改动的文件与函数清单，不要改代码。"
```

**第二步**（在明确文件列表后再实现）：

```bash
./run.sh --permission-mode workspace-write prompt \
"基于上一步列出的文件与函数，实现 CLAW_DEBUG_HTTP=1 调试开关（约束同上），并补充最小测试或可运行验证步骤。"
```

---

## 相关说明

- **`--output-format json`**：便于脚本解析；纯阅读场景可去掉，使用默认文本输出。
- **`--allowedTools read,glob`**：缩小攻击面并减少意外 `bash` 调用；与提示词中「不要执行 bash」一起使用时更一致。
- 与 **DeepSeek + 多工具** 相关的消息序列修复说明，见 [`local-deepseek-deployment.md`](../../README) 第 4 节。
