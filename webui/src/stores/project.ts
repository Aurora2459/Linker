/**
 * Project lifecycle + connection state.
 *
 * `phase` drives which top-level screen renders, so a failed status call can
 * never leave a blank page: it resolves to `error` with a real message.
 */

import { computed, readonly, ref } from 'vue'
import * as api from '@/api/client'
import type { IntegrityReport, PickResult, ProjectInfo, RecentProject, StatusInfo } from '@/api/types'
import { reportError, toastOk } from './toast'
import { asApiError } from '@/api/client'
import zhCN from '@/locales/zh-CN'

export type AppPhase = 'loading' | 'no-project' | 'ready' | 'error'

interface ScreenError {
  title: string
  message: string
  code: string | null
  /** 403 from the local service: Host/CSRF rejection, a different fix. */
  forbidden: boolean
}

const phase = ref<AppPhase>('loading')
const project = ref<ProjectInfo | null>(null)
const serverVersion = ref<string>('')
const serverPort = ref<number>(0)
const recent = ref<RecentProject[]>([])
const error = ref<ScreenError | null>(null)
const busy = ref(false)
const readOnly = computed<boolean>(() => project.value?.readOnly ?? false)

function setError(next: ScreenError): void {
  error.value = next
  phase.value = 'error'
}

function describeStatusFailure(cause: unknown): ScreenError {
  const apiError = asApiError(cause)
  if (apiError && apiError.status === 403) {
    return {
      title: zhCN.error.forbiddenTitle,
      message: zhCN.error.forbiddenBody,
      code: apiError.code,
      forbidden: true,
    }
  }
  if (apiError) {
    return {
      title: zhCN.error.networkTitle,
      message: apiError.message || zhCN.error.networkBody,
      code: apiError.code,
      forbidden: false,
    }
  }
  return {
    title: zhCN.error.networkTitle,
    message: zhCN.error.networkBody,
    code: null,
    forbidden: false,
  }
}

/** Reads /api/status and decides the phase. Safe to call repeatedly. */
export async function loadStatus(): Promise<void> {
  try {
    const status: StatusInfo = await api.getStatus()
    serverVersion.value = status.version
    serverPort.value = status.port
    project.value = status.project
    error.value = null
    phase.value = status.project ? 'ready' : 'no-project'
  } catch (cause) {
    setError(describeStatusFailure(cause))
  }
}

/** Loads the recent-project list; failures degrade to an empty list + toast. */
export async function loadRecent(): Promise<void> {
  try {
    recent.value = await api.getRecentProjects()
  } catch (cause) {
    recent.value = []
    reportError(cause, zhCN.entry.openFailed)
  }
}

/** pick -> open. Returns true when a project ends up open. */
export async function pickAndOpenProject(): Promise<boolean> {
  busy.value = true
  try {
    const picked: PickResult = await api.pickProject()
    if (!picked?.path) {
      reportError(new Error(zhCN.entry.pickerCancelled))
      return false
    }
    return await openProjectByPath(picked.path)
  } catch (cause) {
    reportError(cause, zhCN.entry.openFailed)
    return false
  } finally {
    busy.value = false
  }
}

export async function openProjectByPath(path: string): Promise<boolean> {
  busy.value = true
  try {
    const info = await api.openProject(path)
    project.value = info
    error.value = null
    phase.value = 'ready'
    toastOk(zhCN.toast.projectOpened.replace('{name}', info?.name ?? path))
    await loadRecent()
    return true
  } catch (cause) {
    reportError(cause, zhCN.entry.openFailed)
    return false
  } finally {
    busy.value = false
  }
}

export async function closeCurrentProject(): Promise<void> {
  busy.value = true
  try {
    await api.closeProject()
    project.value = null
    phase.value = 'no-project'
    toastOk(zhCN.toast.projectClosed)
    await loadRecent()
  } catch (cause) {
    reportError(cause)
  } finally {
    busy.value = false
  }
}

/** Refreshes project counters (assetCount/missingCount) without full reload. */
export async function refreshProjectInfo(): Promise<void> {
  try {
    project.value = await api.getProject()
  } catch (cause) {
    reportError(cause)
  }
}

export async function fetchIntegrity(): Promise<IntegrityReport | null> {
  try {
    return await api.getIntegrity()
  } catch (cause) {
    reportError(cause)
    return null
  }
}

export async function cleanupIntegrity(): Promise<boolean> {
  try {
    await api.cleanupIntegrity()
    toastOk(zhCN.toast.rescanDone)
    return true
  } catch (cause) {
    reportError(cause)
    return false
  }
}

export async function rescan(): Promise<void> {
  try {
    await api.rescanProject()
    toastOk(zhCN.toast.rescanDone)
  } catch (cause) {
    reportError(cause)
  }
}

export function useProject() {
  return {
    phase: readonly(phase),
    project: readonly(project),
    recent: readonly(recent),
    error: readonly(error),
    busy: readonly(busy),
    serverVersion: readonly(serverVersion),
    serverPort: readonly(serverPort),
    readOnly,
  }
}

export { project, phase, recent, error }
