<script setup lang="ts">
import { ZConfigProvider } from '@codex-proxy/ui'
import { zhHans } from '@codex-proxy/ui/locale'
import { FlaskConical } from '@lucide/vue'
import OverviewPanel from './components/OverviewPanel.vue'
import PolicyForm from './components/PolicyForm.vue'
import RequestTester from './components/RequestTester.vue'
import { useGateConsole } from './composables/useGateConsole'

defineProps<{
  preview: boolean
}>()

const gate = useGateConsole()
</script>

<template>
  <ZConfigProvider :locale="zhHans">
    <main
      class="flex min-w-0 flex-col gap-4 font-sans text-z-text"
      :style="{ minHeight: preview ? '100dvh' : 'inherit' }"
    >
      <div
        v-if="preview"
        class="flex items-center gap-2 rounded-z bg-z-warning-container px-3 py-2 text-z-sm text-z-warning-on-container"
        role="note"
      >
        <FlaskConical class="size-4 shrink-0" aria-hidden="true" />
        独立模拟预览
      </div>

      <OverviewPanel
        :stats="gate.stats.value"
        :refreshing="gate.refreshing.value"
        :resetting="gate.resettingStats.value"
        @refresh="gate.refresh"
        @reset-stats="gate.clearStats"
      />

      <PolicyForm
        v-model="gate.draft.value"
        :loading="gate.loading.value"
        :saving="gate.saving.value"
        :dirty="gate.dirty.value"
        :error="gate.error.value"
        @save="gate.save"
        @reset="gate.resetDraft"
      />

      <RequestTester
        :testing="gate.testing.value"
        :result="gate.testResult.value"
        @run="gate.runTest"
      />
    </main>
  </ZConfigProvider>
</template>
