<script setup lang="ts">
import type { GateSettings, SignalKind } from '@/api'
import { ZButton, ZCard, ZInput, ZSelect, ZSwitch } from '@codex-proxy/ui'
import { CircleAlert, Plus, Trash2 } from '@lucide/vue'
import { computed } from 'vue'

const props = defineProps<{
  loading: boolean
  saving: boolean
  dirty: boolean
  error: string
}>()

const emit = defineEmits<{
  save: []
  reset: []
}>()

const settings = defineModel<GateSettings>({ required: true })
const disabled = computed(() => props.loading || props.saving)

const MODE_OPTIONS = [
  { label: '拦截模式（返回 403）', value: 'enforce' },
  { label: '审计模式（仅记录不拦截）', value: 'audit' },
]

const SIGNAL_KIND_OPTIONS: Array<{ label: string, value: SignalKind }> = [
  { label: '请求头前缀', value: 'header_prefix' },
  { label: '请求头存在', value: 'header_present' },
  { label: 'JSON 字段路径', value: 'json_path' },
]

function joinTerms(list: string[]): string {
  return list.join(', ')
}

function splitTerms(raw: string): string[] {
  return raw.split(',').map(item => item.trim()).filter(Boolean)
}

function updateSignalPatterns(index: number, raw: string) {
  const target = settings.value.signals[index]
  if (target)
    target.patterns = splitTerms(raw)
}

function addSignal() {
  settings.value.signals.push({
    kind: 'header_present',
    patterns: ['x-custom-signal'],
    required: true,
  })
}

function removeSignal(index: number) {
  settings.value.signals.splice(index, 1)
}

function addAllowRule() {
  settings.value.allowlist.push({
    originator: '',
    userAgentTerms: [],
    bypassSignalGate: false,
  })
}

function removeAllowRule(index: number) {
  settings.value.allowlist.splice(index, 1)
}

function updateAllowTerms(index: number, raw: string) {
  const target = settings.value.allowlist[index]
  if (target)
    target.userAgentTerms = splitTerms(raw)
}

function addDenyRule() {
  settings.value.denylist.push({
    originator: '',
    userAgentTerms: [],
  })
}

function removeDenyRule(index: number) {
  settings.value.denylist.splice(index, 1)
}

function updateDenyTerms(index: number, raw: string) {
  const target = settings.value.denylist[index]
  if (target)
    target.userAgentTerms = splitTerms(raw)
}
</script>

<template>
  <ZCard padding="default">
    <div class="grid min-w-0 gap-5">
      <div class="grid min-w-0 gap-4 sm:grid-cols-2">
        <div class="grid min-w-0 gap-1.5 text-z-xs font-emphasis text-z-text-secondary">
          <span id="gate-mode-label">执行模式</span>
          <ZSelect
            v-model="settings.enforcementMode"
            :options="MODE_OPTIONS"
            :disabled="disabled"
            aria-labelledby="gate-mode-label"
          />
        </div>
        <div class="grid min-w-0 gap-1.5 text-z-xs font-emphasis text-z-text-secondary">
          <span id="rejection-message-label">拒绝提示文案</span>
          <ZInput
            v-model="settings.rejectionMessage"
            :disabled="disabled"
            placeholder="Only official Codex clients are allowed."
            aria-labelledby="rejection-message-label"
          />
        </div>
      </div>

      <section class="grid min-w-0 gap-3 rounded-z border border-z-border-subtle p-3.5">
        <span class="text-z-sm font-emphasis text-z-text">OpenAI / Codex</span>

        <div class="grid gap-3 sm:grid-cols-3">
          <div class="flex items-center justify-between gap-3 rounded-z border border-z-border-subtle px-3 py-2">
            <span id="reject-chat-label" class="text-z-xs text-z-text">拒绝 /v1/chat/completions</span>
            <ZSwitch
              v-model="settings.rejectChatCompletions"
              :disabled="disabled"
              aria-labelledby="reject-chat-label"
            />
          </div>
          <div class="flex items-center justify-between gap-3 rounded-z border border-z-border-subtle px-3 py-2">
            <span id="reject-auto-review-label" class="text-z-xs text-z-text">拒绝自动审批（auto-review）</span>
            <ZSwitch
              v-model="settings.rejectAutoReview"
              :disabled="disabled"
              aria-labelledby="reject-auto-review-label"
            />
          </div>
          <div class="flex items-center justify-between gap-3 rounded-z border border-z-border-subtle px-3 py-2">
            <span id="codex-version-req-label" class="text-z-xs text-z-text">要求可解析版本号</span>
            <ZSwitch
              v-model="settings.requireVersion"
              :disabled="disabled"
              aria-labelledby="codex-version-req-label"
            />
          </div>
        </div>

        <div class="grid gap-3 sm:grid-cols-2">
          <div class="grid gap-1.5 text-z-xs text-z-text-secondary">
            <span>最低版本（留空不限）</span>
            <ZInput
              v-model="settings.minVersion"
              :disabled="disabled"
              placeholder="例如 0.100.0"
              aria-label="Codex 最低版本"
            />
          </div>
          <div class="grid gap-1.5 text-z-xs text-z-text-secondary">
            <span>最高版本（留空不限）</span>
            <ZInput
              v-model="settings.maxVersion"
              :disabled="disabled"
              placeholder="例如 0.200.0"
              aria-label="Codex 最高版本"
            />
          </div>
        </div>

        <div class="grid gap-2">
          <div class="flex items-center justify-between gap-2">
            <span class="text-z-xs font-emphasis text-z-text-secondary">引擎信号（已启用项需全部满足）</span>
            <ZButton variant="link" size="small" :disabled="disabled" @click="addSignal">
              <Plus class="size-3.5" aria-hidden="true" />
              新增信号
            </ZButton>
          </div>
          <div
            v-for="(signal, idx) in settings.signals"
            :key="idx"
            class="grid items-center gap-2 rounded-z border border-z-border-subtle p-2.5 sm:grid-cols-[140px_1fr_auto_auto]"
          >
            <ZSelect
              v-model="signal.kind"
              :options="SIGNAL_KIND_OPTIONS"
              :disabled="disabled"
              aria-label="信号类型"
            />
            <ZInput
              :model-value="joinTerms(signal.patterns)"
              :disabled="disabled"
              placeholder="多个匹配值用逗号分隔"
              aria-label="信号匹配值"
              @update:model-value="value => updateSignalPatterns(idx, String(value))"
            />
            <ZSwitch
              v-model="signal.required"
              :disabled="disabled"
              aria-label="启用该信号"
            />
            <ZButton
              variant="link"
              size="small"
              :disabled="disabled"
              aria-label="删除信号"
              @click="removeSignal(idx)"
            >
              <Trash2 class="size-3.5" aria-hidden="true" />
            </ZButton>
          </div>
        </div>
      </section>

      <section class="grid min-w-0 gap-2.5 rounded-z border border-z-border-subtle p-3.5">
        <div class="flex items-center justify-between gap-2">
          <span class="text-z-sm font-emphasis text-z-text">自定义放行白名单</span>
          <ZButton variant="link" size="small" :disabled="disabled" @click="addAllowRule">
            <Plus class="size-3.5" aria-hidden="true" />
            添加
          </ZButton>
        </div>
        <div
          v-for="(rule, idx) in settings.allowlist"
          :key="idx"
          class="grid items-center gap-2 sm:grid-cols-[180px_1fr_auto_auto]"
        >
          <ZInput
            v-model="rule.originator"
            :disabled="disabled"
            placeholder="originator（精确）"
            aria-label="白名单 originator"
          />
          <ZInput
            :model-value="joinTerms(rule.userAgentTerms)"
            :disabled="disabled"
            placeholder="User-Agent 必含词，逗号分隔"
            aria-label="白名单 User-Agent 特征"
            @update:model-value="value => updateAllowTerms(idx, String(value))"
          />
          <div class="flex items-center gap-1.5 text-z-xs text-z-text-secondary">
            <ZSwitch
              v-model="rule.bypassSignalGate"
              :disabled="disabled"
              aria-label="跳过引擎信号"
            />
            <span>跳过信号</span>
          </div>
          <ZButton
            variant="link"
            size="small"
            :disabled="disabled"
            aria-label="删除白名单规则"
            @click="removeAllowRule(idx)"
          >
            <Trash2 class="size-3.5" aria-hidden="true" />
          </ZButton>
        </div>
      </section>

      <section class="grid min-w-0 gap-2.5 rounded-z border border-z-border-subtle p-3.5">
        <div class="flex items-center justify-between gap-2">
          <span class="text-z-sm font-emphasis text-z-text">自定义拦截黑名单</span>
          <ZButton variant="link" size="small" :disabled="disabled" @click="addDenyRule">
            <Plus class="size-3.5" aria-hidden="true" />
            添加
          </ZButton>
        </div>
        <div
          v-for="(rule, idx) in settings.denylist"
          :key="idx"
          class="grid items-center gap-2 sm:grid-cols-[180px_1fr_auto]"
        >
          <ZInput
            v-model="rule.originator"
            :disabled="disabled"
            placeholder="originator（可选）"
            aria-label="黑名单 originator"
          />
          <ZInput
            :model-value="joinTerms(rule.userAgentTerms)"
            :disabled="disabled"
            placeholder="User-Agent 命中词，逗号分隔"
            aria-label="黑名单 User-Agent 特征"
            @update:model-value="value => updateDenyTerms(idx, String(value))"
          />
          <ZButton
            variant="link"
            size="small"
            :disabled="disabled"
            aria-label="删除黑名单规则"
            @click="removeDenyRule(idx)"
          >
            <Trash2 class="size-3.5" aria-hidden="true" />
          </ZButton>
        </div>
      </section>

      <div class="flex flex-wrap items-center gap-3">
        <ZButton
          type="primary"
          :loading="saving"
          :disabled="disabled || !dirty"
          @click="emit('save')"
        >
          保存设置
        </ZButton>
        <ZButton
          v-if="dirty"
          :disabled="disabled"
          @click="emit('reset')"
        >
          还原
        </ZButton>
        <p v-if="error" class="m-0 flex items-start gap-2 text-z-sm text-z-error-text" role="alert">
          <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          {{ error }}
        </p>
      </div>
    </div>
  </ZCard>
</template>
