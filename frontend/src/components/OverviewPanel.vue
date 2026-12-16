<script setup lang="ts">
import type { TelemetrySnapshot } from '@/api'
import { ZButton, ZCard, ZTag } from '@codex-proxy/ui'
import { RefreshCw, Trash2 } from '@lucide/vue'

defineProps<{
  stats: TelemetrySnapshot
  refreshing: boolean
  resetting: boolean
}>()

const emit = defineEmits<{
  refresh: []
  resetStats: []
}>()

const REASON_LABELS: Record<string, string> = {
  denylisted: '命中黑名单',
  chat_completions_blocked: 'Chat 接口拦截',
  not_official_client: '非官方客户端',
  version_undetectable: '版本无法识别',
  version_too_low: '版本过低',
  version_too_high: '版本过高',
  missing_engine_signal: '缺少引擎信号',
  missing_claude_headers: '缺少官方头',
  invalid_claude_metadata: '会话标识无效',
  missing_claude_system_signature: '缺少系统签名',
}

function formatTime(ms: number): string {
  if (!ms)
    return '-'
  return new Date(ms).toLocaleTimeString('zh-CN', { hour12: false })
}

function reasonText(code: string): string {
  return REASON_LABELS[code] ?? code
}
</script>

<template>
  <ZCard padding="default">
    <div class="grid min-w-0 gap-4">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-z-sm font-emphasis text-z-text">拦截概览</span>
        <div class="flex items-center gap-2">
          <ZButton
            variant="link"
            size="small"
            :loading="refreshing"
            :disabled="refreshing"
            @click="emit('refresh')"
          >
            <RefreshCw v-if="!refreshing" class="size-3.5" aria-hidden="true" />
            刷新
          </ZButton>
          <ZButton
            variant="link"
            size="small"
            :loading="resetting"
            :disabled="resetting"
            @click="emit('resetStats')"
          >
            <Trash2 v-if="!resetting" class="size-3.5" aria-hidden="true" />
            清零
          </ZButton>
        </div>
      </div>

      <div class="grid gap-3 sm:grid-cols-3">
        <div class="rounded-z border border-z-border-subtle px-3.5 py-2.5">
          <div class="text-z-xs text-z-text-secondary">
            已放行
          </div>
          <div class="mt-1 text-z-xl font-emphasis tabular-nums text-z-text">
            {{ stats.allowedTotal }}
          </div>
        </div>
        <div class="rounded-z border border-z-border-subtle px-3.5 py-2.5">
          <div class="text-z-xs text-z-text-secondary">
            已拦截
          </div>
          <div class="mt-1 text-z-xl font-emphasis tabular-nums text-z-error-text">
            {{ stats.rejectedTotal }}
          </div>
        </div>
        <div class="rounded-z border border-z-border-subtle px-3.5 py-2.5">
          <div class="text-z-xs text-z-text-secondary">
            审计命中
          </div>
          <div class="mt-1 text-z-xl font-emphasis tabular-nums text-z-text">
            {{ stats.auditedTotal }}
          </div>
        </div>
      </div>

      <div v-if="stats.recentBlocked.length > 0" class="grid min-w-0 gap-2">
        <div class="text-z-xs font-emphasis text-z-text-secondary">
          最近拦截记录（{{ stats.recentBlocked.length }}）
        </div>
        <div class="max-h-64 overflow-y-auto rounded-z border border-z-border-subtle divide-y divide-z-border-subtle">
          <div
            v-for="(item, idx) in stats.recentBlocked"
            :key="`${item.timestampMs}-${idx}`"
            class="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-z-xs"
          >
            <div class="flex min-w-0 flex-wrap items-center gap-2">
              <span class="tabular-nums text-z-text-secondary">{{ formatTime(item.timestampMs) }}</span>
              <ZTag :type="item.action === 'rejected' ? 'danger' : 'warning'" size="small">
                {{ item.action === 'rejected' ? '拦截' : '审计' }}
              </ZTag>
              <ZTag size="small">
                {{ item.protocol }}
              </ZTag>
              <span class="font-medium text-z-text">{{ reasonText(item.reason) }}</span>
              <span v-if="item.detail" class="text-z-text-secondary">({{ item.detail }})</span>
            </div>
            <div class="max-w-full truncate font-mono text-z-text-secondary">
              {{ item.userAgent || '(空 User-Agent)' }}
              <template v-if="item.originator">
                · {{ item.originator }}
              </template>
            </div>
          </div>
        </div>
      </div>
    </div>
  </ZCard>
</template>
