/** Human-facing formatters. All output strings come from the locale module. */

import zhCN from '@/locales/zh-CN'

const BYTE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB']

/** Byte size with one decimal for larger units; em dash for unknown. */
export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) return '—'
  if (bytes < 1024) return `${bytes} B`
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < BYTE_UNITS.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${BYTE_UNITS[unit]}`
}

function pad(value: number): string {
  return value < 10 ? `0${value}` : String(value)
}

/** Absolute timestamp, e.g. 2026-11-24 21:08. */
export function formatDateTime(ms: number | null | undefined): string {
  if (!ms || !Number.isFinite(ms) || ms <= 0) return zhCN.time.never
  const date = new Date(ms)
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(
    date.getMinutes(),
  )}`
}

/** Date only, e.g. 2026-11-24. */
export function formatDate(ms: number | null | undefined): string {
  if (!ms || !Number.isFinite(ms) || ms <= 0) return zhCN.time.never
  const date = new Date(ms)
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

/** Relative time used in compact lists. */
export function formatRelativeTime(ms: number | null | undefined): string {
  if (!ms || !Number.isFinite(ms) || ms <= 0) return zhCN.time.never
  const delta = Date.now() - ms
  if (delta < 0) return formatDateTime(ms)
  const minute = 60_000
  const hour = 60 * minute
  const day = 24 * hour
  if (delta < minute) return zhCN.time.justNow
  if (delta < hour) return zhCN.time.minutesAgo.replace('{n}', String(Math.floor(delta / minute)))
  if (delta < day) return zhCN.time.hoursAgo.replace('{n}', String(Math.floor(delta / hour)))
  if (delta < 30 * day) return zhCN.time.daysAgo.replace('{n}', String(Math.floor(delta / day)))
  return formatDate(ms)
}

/** Short hash for display; full value stays available via copy. */
export function shortHash(hash: string | null | undefined, length = 10): string {
  if (!hash) return '—'
  return hash.length <= length ? hash : hash.slice(0, length)
}

/** Kind label for a UI chip / badge. */
export function kindLabel(kind: string): string {
  switch (kind) {
    case 'image':
      return zhCN.preview.image
    case 'video':
      return zhCN.preview.video
    case 'audio':
      return zhCN.preview.audio
    case 'markdown':
      return zhCN.preview.markdown
    case 'text':
      return zhCN.preview.text
    case 'dir':
      return zhCN.tree.title
    default:
      return zhCN.preview.other
  }
}

/** Left-pads a number for tabular alignment. */
export function padNumber(value: number, width: number): string {
  return String(value).padStart(width, '0')
}

/**
 * Suggests the next version display name.
 * `1.2` -> `1.3`; `v2` -> `v3`; anything non-numeric yields '' so the field
 * stays empty rather than inventing a scheme.
 */
export function suggestNextVersionName(lastDisplayName: string | null | undefined): string {
  if (!lastDisplayName) return ''
  const trimmed = lastDisplayName.trim()
  if (!trimmed) return ''
  const match = /^(.*?)(\d+)(\D*)$/.exec(trimmed)
  if (!match) return ''
  const [, prefix, digits, suffix] = match
  const next = String(Number.parseInt(digits, 10) + 1).padStart(digits.length, '0')
  return `${prefix}${next}${suffix}`
}

/** Collapses whitespace and truncates for one-line previews. */
export function summarize(text: string, max = 140): string {
  const flat = text.replace(/\s+/g, ' ').trim()
  return flat.length <= max ? flat : `${flat.slice(0, max)}…`
}
