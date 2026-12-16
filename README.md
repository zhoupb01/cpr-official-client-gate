# Official Client Gate（官方客户端门禁）

[Codex Proxy RS](https://github.com/zyycn/codex-proxy-rs) 开源插件（MIT）。在网关请求中间件阶段拦截所有非官方客户端请求，未通过校验的请求直接返回按协议对齐的 HTTP `403`，不触碰上游账号、不消耗额度。

## 校验能力

- **OpenAI Responses（Codex）**
  - 严格前缀匹配官方客户端 `User-Agent` 家族（`codex_cli_rs/`、`codex-tui/`、`codex_vscode/`、`codex_vscode_copilot/`、`codex_app/`、`codex_chatgpt_desktop/`、`codex_atlas/`、`codex_exec/`、`codex_sdk_ts/`、`Codex `）、官方尾部括号标记与官方 `originator`
  - 可选要求可解析三段语义版本号，支持设置最低 / 最高版本范围
  - 可配置引擎信号门（已启用规则之间 AND、单条多匹配项之间 OR，支持请求头前缀、请求头存在性与 JSON 字段路径；默认要求 `x-codex-` 请求头前缀）；只读目录查询（如 `GET /v1/models`）自动跳过执行态信号，避免误伤官方客户端模型拉取
- **OpenAI Chat Completions**
  - 默认拒绝 `/v1/chat/completions`（官方 Codex CLI 不走该端点），也可在管理页切换为沿用 OpenAI 规则校验
- **Anthropic Messages（Claude Code）**
  - 校验 `claude-cli/x.y.z` 前缀与可选版本范围
  - 严格模式下同时校验官方请求头（`anthropic-version`、`anthropic-beta`、`x-app`）、`metadata.user_id` 格式（兼容传统串与新版 JSON 串）以及系统提示词 / 计费归因块标记；自动放行已通过 UA 校验的 `/messages/count_tokens` 与 `max_tokens=1` 连通性探测
- **Google GenAI**
  - 校验 `GeminiCLI/`、`gemini-cli/` 与 `antigravity/` 官方客户端前缀
- **非对称自定义规则**
  - **拦截黑名单（OR）**：优先级最高，命中 `originator` 或任一 `User-Agent` 关键词即拒绝
  - **放行白名单（AND）**：必须同时匹配精确 `originator` 与全部 `User-Agent` 特征词，可按条配置是否跳过引擎信号门
- **管理控制台**
  - 支持「拦截模式（返回 403）」与「审计模式（仅记录日志与面板统计，不拦截）」一键切换
  - 实时展示放行 / 拦截 / 审计计数与最近 50 条拦截记录（自动脱敏，不记录认证头与请求正文）
  - 内置规则试测器，可直接输入协议、请求头与正文验证命中结果

## 安装

要求宿主版本 `Codex Proxy RS >= 3.65.0, < 4.0.0`。

1. 在 CPR 后台打开「插件管理」→ 点击安装 → 来源选 **GitHub**
2. 填写仓库 `zhoupb01/cpr-official-client-gate`（标签留空即安装最新稳定版，或手动上传 Release 中的 `.tar.gz` 安装包）
3. 确认安装并启用，打开左侧插件页「官方客户端门禁」按需调整策略（默认即开启全协议拦截）

如需按 Client Key 或账号分组限定生效范围，可在 CPR 插件详情的「高级设置」中直接配置 `request` 中间件绑定范围。

## 本地开发与打包

需要 Node 24（pnpm）和 Docker（容器内运行固定 Rust `1.99.1`，本机无需安装 rustup）：

```bash
# 后端检查与测试
scripts/cargo fmt --check
scripts/cargo clippy --all-targets
scripts/cargo test

# 前端检查与构建
(cd frontend && corepack pnpm install && corepack pnpm typecheck && corepack pnpm lint && corepack pnpm build)

# 打包（默认 x86_64-unknown-linux-gnu，可传 aarch64-unknown-linux-gnu）
scripts/package
```

产物输出在 `dist/`（`.tar.gz` 安装包与 `.sha256` 校验文件）。

## 许可证

[MIT](LICENSE)
