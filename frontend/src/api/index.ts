// @env browser
import type {
  DryRunInput,
  DryRunResult,
  GateSettings,
  OverviewPayload,
  PluginHost,
  TelemetrySnapshot,
} from './types'

export type * from './types'

function getHost(): PluginHost {
  const host = window.codexProxyPlugin
  if (!host || host.version !== 2)
    throw new Error('请从网关的插件管理页面打开')
  return host
}

async function request<T>(method: 'GET' | 'POST', path: string, data?: unknown): Promise<T> {
  const reply = await getHost().request({
    method,
    path,
    ...(data === undefined
      ? {}
      : {
          contentType: 'application/json',
          body: JSON.stringify(data),
        }),
  })
  const value = JSON.parse(new TextDecoder().decode(reply.body)) as T & { error?: string }
  if (reply.status < 200 || reply.status >= 300)
    throw new Error(value.error ?? `插件请求失败（HTTP ${reply.status}）`)
  return value
}

export function fetchOverview(): Promise<OverviewPayload> {
  return request('GET', 'api/overview')
}

export async function saveSettings(settings: GateSettings): Promise<GateSettings> {
  const reply = await request<{ settings: GateSettings }>('POST', 'api/settings', settings)
  return reply.settings
}

export async function resetStats(): Promise<TelemetrySnapshot> {
  const reply = await request<{ stats: TelemetrySnapshot }>('POST', 'api/stats/reset', {})
  return reply.stats
}

export function runDryTest(input: DryRunInput): Promise<DryRunResult> {
  return request('POST', 'api/test', input)
}
