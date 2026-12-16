// @env browser
import type { DryRunInput, GateSettings, PluginHost, TelemetrySnapshot } from '@/api'
import { applyTheme, createTheme } from '@codex-proxy/ui/theme'

const encoder = new TextEncoder()

let mockSettings: GateSettings = {
  enforcementMode: 'enforce',
  rejectionMessage: 'Only official Codex clients are allowed.',
  rejectChatCompletions: true,
  rejectAutoReview: true,
  requireVersion: true,
  minVersion: '',
  maxVersion: '',
  signals: [
    {
      kind: 'header_prefix',
      patterns: ['x-codex-'],
      required: true,
    },
    {
      kind: 'header_present',
      patterns: ['session-id', 'session_id'],
      required: false,
    },
    {
      kind: 'header_present',
      patterns: ['thread-id', 'thread_id'],
      required: false,
    },
    {
      kind: 'json_path',
      patterns: ['client_metadata.x-codex-window-id', 'client_metadata.x-codex-installation-id'],
      required: false,
    },
  ],
  allowlist: [],
  denylist: [],
}

let mockStats: TelemetrySnapshot = {
  allowedTotal: 142,
  rejectedTotal: 9,
  auditedTotal: 0,
  byProtocol: { openai: 6, chat_completions: 3 },
  byReason: { not_official_client: 6, chat_completions_blocked: 3 },
  recentBlocked: [
    {
      timestampMs: Date.now() - 45_000,
      action: 'rejected',
      protocol: 'chat_completions',
      endpoint: '/v1/chat/completions',
      transport: 'http_json',
      userAgent: 'OpenAI/JS 4.82.0',
      originator: '',
      detectedVersion: null,
      reason: 'chat_completions_blocked',
      detail: null,
    },
    {
      timestampMs: Date.now() - 180_000,
      action: 'rejected',
      protocol: 'openai',
      endpoint: '/v1/responses',
      transport: 'http_sse',
      userAgent: 'python-httpx/0.27.2',
      originator: '',
      detectedVersion: null,
      reason: 'not_official_client',
      detail: null,
    },
  ],
}

function json(value: unknown, status = 200) {
  return {
    status,
    contentType: 'application/json',
    body: encoder.encode(JSON.stringify(value)).buffer,
  }
}

const request: PluginHost['request'] = async (input) => {
  await new Promise(resolve => window.setTimeout(resolve, 80))
  if (input.method === 'GET' && input.path === 'api/overview')
    return json({ settings: mockSettings, stats: mockStats })
  if (input.method === 'POST' && input.path === 'api/settings' && input.body) {
    mockSettings = JSON.parse(input.body) as GateSettings
    return json({ settings: mockSettings })
  }
  if (input.method === 'POST' && input.path === 'api/stats/reset') {
    mockStats = {
      allowedTotal: 0,
      rejectedTotal: 0,
      auditedTotal: 0,
      byProtocol: {},
      byReason: {},
      recentBlocked: [],
    }
    return json({ stats: mockStats })
  }
  if (input.method === 'POST' && input.path === 'api/test' && input.body) {
    const parsed = JSON.parse(input.body) as DryRunInput
    const blockedChat = parsed.protocol === 'chat_completions' && mockSettings.rejectChatCompletions
    const blockedAutoReview = mockSettings.rejectAutoReview && (
      parsed.headers.some(h => h.name.toLowerCase() === 'x-openai-subagent' && h.value.toLowerCase() === 'guardian')
      || parsed.body.includes('codex-auto-review')
    )
    const allowed = !blockedChat && !blockedAutoReview && parsed.userAgent.toLowerCase().startsWith('codex_cli_rs/')
    const reason = blockedChat
      ? 'chat_completions_blocked'
      : blockedAutoReview
        ? 'auto_review_blocked'
        : allowed
          ? 'matched_official_codex_ua'
          : 'not_official_client'
    return json({
      enforcementMode: mockSettings.enforcementMode,
      verdict: {
        allowed,
        reason,
        detectedVersion: null,
        detail: null,
        clientMessage: allowed ? null : mockSettings.rejectionMessage,
      },
    })
  }
  return json({ error: '未找到管理接口' }, 404)
}

export function installPreviewHost(): boolean {
  if (!import.meta.env.DEV)
    return false
  const theme = new URLSearchParams(window.location.search).get('theme') === 'dark'
    ? 'dark'
    : 'light'
  applyTheme(document.documentElement, createTheme({ scheme: theme }))
  const host: PluginHost = { version: 2, theme, request }
  Object.defineProperty(window, 'codexProxyPlugin', { configurable: true, value: host })
  return true
}
