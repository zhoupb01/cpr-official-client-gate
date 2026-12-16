export interface PluginHostRequest {
  method: 'GET' | 'POST'
  path: string
  contentType?: string
  body?: string
}

export interface PluginHostResponse {
  status: number
  contentType: string
  body: ArrayBuffer
}

export interface PluginHost {
  readonly version: 2
  readonly theme: 'light' | 'dark'
  request: (input: PluginHostRequest) => Promise<PluginHostResponse>
}

export type EnforcementMode = 'enforce' | 'audit'
export type SignalKind = 'header_prefix' | 'header_present' | 'json_path'

export interface SignalRule {
  kind: SignalKind
  patterns: string[]
  required: boolean
}

export interface OpenAiPolicy {
  enabled: boolean
  rejectChatCompletions: boolean
  requireVersion: boolean
  minVersion: string
  maxVersion: string
  signals: SignalRule[]
}

export interface AnthropicPolicy {
  enabled: boolean
  strictHeadersAndBody: boolean
  minVersion: string
  maxVersion: string
}

export interface GenAiPolicy {
  enabled: boolean
}

export interface AllowRule {
  originator: string
  userAgentTerms: string[]
  bypassSignalGate: boolean
}

export interface DenyRule {
  originator: string
  userAgentTerms: string[]
}

export interface GateSettings {
  enforcementMode: EnforcementMode
  rejectionMessage: string
  openai: OpenAiPolicy
  anthropic: AnthropicPolicy
  genai: GenAiPolicy
  allowlist: AllowRule[]
  denylist: DenyRule[]
}

export interface BlockedEvent {
  timestampMs: number
  action: 'rejected' | 'audited'
  protocol: string
  endpoint: string
  transport: string
  userAgent: string
  originator: string
  detectedVersion: string | null
  reason: string
  detail: string | null
}

export interface TelemetrySnapshot {
  allowedTotal: number
  rejectedTotal: number
  auditedTotal: number
  byProtocol: Record<string, number>
  byReason: Record<string, number>
  recentBlocked: BlockedEvent[]
}

export interface OverviewPayload {
  settings: GateSettings
  stats: TelemetrySnapshot
}

export interface DryRunInput {
  protocol: string
  endpoint: string
  operation: string
  userAgent: string
  originator: string
  headers: Array<{ name: string, value: string }>
  body: string
}

export interface GateVerdict {
  allowed: boolean
  reason: string
  detectedVersion: string | null
  detail: string | null
  clientMessage: string | null
}

export interface DryRunResult {
  enforcementMode: EnforcementMode
  verdict: GateVerdict
}
