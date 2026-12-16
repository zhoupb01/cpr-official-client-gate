<script setup lang="ts">
import type { DryRunInput, DryRunResult } from '@/api'
import { ZButton, ZCard, ZInput, ZSelect, ZTag, ZTextarea } from '@codex-proxy/ui'
import { ref } from 'vue'

defineProps<{
  testing: boolean
  result: DryRunResult | null
}>()

const emit = defineEmits<{
  run: [input: DryRunInput]
}>()

const protocol = ref('openai')
const userAgent = ref('codex_cli_rs/0.118.0 (Mac OS 15.3.0; arm64)')
const originator = ref('codex_cli_rs')
const extraHeaders = ref('x-codex-window-id: win_demo_1')
const bodyText = ref('')

const PROTOCOL_OPTIONS = [
  { label: 'OpenAI Responses (openai)', value: 'openai' },
  { label: 'Chat Completions (chat_completions)', value: 'chat_completions' },
  { label: 'Anthropic Messages (anthropic)', value: 'anthropic' },
  { label: 'Google GenAI (genai)', value: 'genai' },
]

function parseHeaders(raw: string): Array<{ name: string, value: string }> {
  return raw
    .split('\n')
    .map(line => line.trim())
    .filter(Boolean)
    .flatMap((line) => {
      const idx = line.indexOf(':')
      if (idx <= 0)
        return []
      return [
        {
          name: line.slice(0, idx).trim(),
          value: line.slice(idx + 1).trim(),
        },
      ]
    })
}

function submit() {
  emit('run', {
    protocol: protocol.value,
    endpoint: '',
    operation: 'generate',
    userAgent: userAgent.value,
    originator: originator.value,
    headers: parseHeaders(extraHeaders.value),
    body: bodyText.value,
  })
}
</script>

<template>
  <ZCard padding="default">
    <div class="grid min-w-0 gap-4">
      <div class="text-z-sm font-emphasis text-z-text">
        规则试测
      </div>

      <div class="grid gap-3 sm:grid-cols-3">
        <div class="grid gap-1.5 text-z-xs text-z-text-secondary">
          <span>协议</span>
          <ZSelect
            v-model="protocol"
            :options="PROTOCOL_OPTIONS"
            aria-label="试测协议"
          />
        </div>
        <div class="grid gap-1.5 text-z-xs text-z-text-secondary">
          <span>User-Agent</span>
          <ZInput
            v-model="userAgent"
            placeholder="codex_cli_rs/0.118.0 ..."
            aria-label="试测 User-Agent"
          />
        </div>
        <div class="grid gap-1.5 text-z-xs text-z-text-secondary">
          <span>originator</span>
          <ZInput
            v-model="originator"
            placeholder="codex_cli_rs"
            aria-label="试测 originator"
          />
        </div>
      </div>

      <div class="grid gap-3 sm:grid-cols-2">
        <div class="grid gap-1.5 text-z-xs text-z-text-secondary">
          <span>附加请求头（每行 Key: Value）</span>
          <ZTextarea
            v-model="extraHeaders"
            :rows="3"
            placeholder="x-codex-window-id: win_123"
            aria-label="附加请求头"
          />
        </div>
        <div class="grid gap-1.5 text-z-xs text-z-text-secondary">
          <span>请求正文 JSON（可选）</span>
          <ZTextarea
            v-model="bodyText"
            :rows="3"
            placeholder="{}"
            aria-label="试测请求正文"
          />
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-3">
        <ZButton type="primary" :loading="testing" @click="submit">
          运行试测
        </ZButton>
        <div v-if="result" class="flex flex-wrap items-center gap-2 text-z-xs">
          <ZTag :type="result.verdict.allowed ? 'success' : 'danger'" size="small">
            {{ result.verdict.allowed ? '放行' : '拦截' }}
          </ZTag>
          <span class="font-mono text-z-text">{{ result.verdict.reason }}</span>
          <span v-if="result.verdict.detectedVersion" class="text-z-text-secondary">
            v{{ result.verdict.detectedVersion }}
          </span>
          <span v-if="result.verdict.detail" class="text-z-text-secondary">
            ({{ result.verdict.detail }})
          </span>
          <span v-if="result.verdict.clientMessage" class="text-z-error-text">
            {{ result.verdict.clientMessage }}
          </span>
        </div>
      </div>
    </div>
  </ZCard>
</template>
