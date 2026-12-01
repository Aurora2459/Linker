/**
 * Toast queue. Every API failure funnels through `pushError`, so no error is
 * swallowed: the server's {code,message} reaches the user verbatim.
 */

import { readonly, ref } from 'vue'
import zhCN from '@/locales/zh-CN'
import { asApiError } from '@/api/client'

export type ToastTone = 'ok' | 'danger' | 'warn' | 'info'

export interface Toast {
  id: number
  tone: ToastTone
  message: string
  detail: string | null
  /** ms; 0 means sticky (errors stay until dismissed). */
  ttl: number
}

const items = ref<Toast[]>([])
let nextId = 1

function push(tone: ToastTone, message: string, detail: string | null = null, ttl = 3600): number {
  const id = nextId++
  items.value = [...items.value, { id, tone, message, detail, ttl }]
  if (ttl > 0) {
    window.setTimeout(() => dismiss(id), ttl)
  }
  return id
}

export function dismiss(id: number): void {
  items.value = items.value.filter((toast) => toast.id !== id)
}

export function dismissAll(): void {
  items.value = []
}

export function toastOk(message: string, detail: string | null = null): number {
  return push('ok', message, detail, 2600)
}

export function toastInfo(message: string, detail: string | null = null): number {
  return push('info', message, detail, 3200)
}

export function toastWarn(message: string, detail: string | null = null): number {
  return push('warn', message, detail, 5000)
}

/** Errors are sticky so the user can read the code and message. */
export function toastError(message: string, detail: string | null = null): number {
  return push('danger', message, detail, 0)
}

/**
 * Single funnel for API failures: prefers the server's message, falls back to
 * the localized generic text, and exposes the code for support.
 */
export function reportError(error: unknown, fallback: string = zhCN.error.toastTitle): number {
  const apiError = asApiError(error)
  if (apiError) {
    const detail = apiError.code ? `${apiError.code}` : null
    return toastError(apiError.message || fallback, detail)
  }
  if (error instanceof Error) {
    return toastError(error.message || fallback, null)
  }
  return toastError(fallback, null)
}

export const toasts = readonly(items)
