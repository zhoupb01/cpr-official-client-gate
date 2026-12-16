import type { DryRunInput, DryRunResult, GateSettings, TelemetrySnapshot } from '@/api'
import { createNotification } from '@codex-proxy/ui'
import { zhHans } from '@codex-proxy/ui/locale'
import { computed, onMounted, ref } from 'vue'
import { fetchOverview, resetStats, runDryTest, saveSettings } from '@/api'

const notification = createNotification({ locale: zhHans })

const DEFAULT_SETTINGS: GateSettings = {
  enforcementMode: 'enforce',
  rejectionMessage: 'Only official clients are allowed.',
  openai: {
    enabled: true,
    rejectChatCompletions: true,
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
  },
  anthropic: {
    enabled: true,
    strictHeadersAndBody: true,
    minVersion: '',
    maxVersion: '',
  },
  genai: {
    enabled: true,
  },
  allowlist: [],
  denylist: [],
}

const EMPTY_STATS: TelemetrySnapshot = {
  allowedTotal: 0,
  rejectedTotal: 0,
  auditedTotal: 0,
  byProtocol: {},
  byReason: {},
  recentBlocked: [],
}

function cloneSettings(input: GateSettings): GateSettings {
  return JSON.parse(JSON.stringify(input)) as GateSettings
}

export function useGateConsole() {
  const saved = ref<GateSettings>(cloneSettings(DEFAULT_SETTINGS))
  const draft = ref<GateSettings>(cloneSettings(DEFAULT_SETTINGS))
  const stats = ref<TelemetrySnapshot>({ ...EMPTY_STATS })
  const loading = ref(true)
  const refreshing = ref(false)
  const saving = ref(false)
  const resettingStats = ref(false)
  const testing = ref(false)
  const testResult = ref<DryRunResult | null>(null)
  const error = ref('')

  const dirty = computed(() => JSON.stringify(draft.value) !== JSON.stringify(saved.value))

  async function load(preserveDraft = false) {
    if (preserveDraft)
      refreshing.value = true
    else
      loading.value = true
    error.value = ''
    try {
      const payload = await fetchOverview()
      stats.value = payload.stats
      saved.value = cloneSettings(payload.settings)
      if (!preserveDraft || !dirty.value)
        draft.value = cloneSettings(payload.settings)
    }
    catch (err) {
      error.value = err instanceof Error
        ? err.message
        : '读取插件数据失败'
    }
    finally {
      loading.value = false
      refreshing.value = false
    }
  }

  async function save() {
    saving.value = true
    error.value = ''
    try {
      const next = await saveSettings(cloneSettings(draft.value))
      saved.value = cloneSettings(next)
      draft.value = cloneSettings(next)
      notification.success({ message: '已保存' })
    }
    catch (err) {
      error.value = err instanceof Error
        ? err.message
        : '保存设置失败'
    }
    finally {
      saving.value = false
    }
  }

  function resetDraft() {
    draft.value = cloneSettings(saved.value)
    error.value = ''
  }

  async function clearStats() {
    resettingStats.value = true
    error.value = ''
    try {
      stats.value = await resetStats()
      notification.success({ message: '统计已清零' })
    }
    catch (err) {
      error.value = err instanceof Error
        ? err.message
        : '清零统计失败'
    }
    finally {
      resettingStats.value = false
    }
  }

  async function runTest(input: DryRunInput) {
    testing.value = true
    error.value = ''
    try {
      testResult.value = await runDryTest(input)
      notification.success({
        message: testResult.value.verdict.allowed ? '试测结果：放行' : '试测结果：拦截',
      })
    }
    catch (err) {
      error.value = err instanceof Error
        ? err.message
        : '试测失败'
    }
    finally {
      testing.value = false
    }
  }

  onMounted(() => {
    void load(false)
  })

  return {
    draft,
    stats,
    loading,
    refreshing,
    saving,
    resettingStats,
    testing,
    testResult,
    dirty,
    error,
    refresh: () => load(true),
    save,
    resetDraft,
    clearStats,
    runTest,
  }
}
