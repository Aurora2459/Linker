/**
 * Theme state: follows prefers-color-scheme by default, user choice persisted.
 * Module-level reactive state doubles as the store (no Pinia by design).
 */

import { computed, ref, watch } from 'vue'

export type ThemeChoice = 'system' | 'light' | 'dark'
export type ResolvedTheme = 'light' | 'dark'

const STORAGE_KEY = 'linker.theme'

function readStored(): ThemeChoice {
  try {
    const value = localStorage.getItem(STORAGE_KEY)
    if (value === 'light' || value === 'dark' || value === 'system') return value
  } catch {
    /* storage unavailable: fall through to default */
  }
  return 'system'
}

const media = typeof window !== 'undefined' ? window.matchMedia('(prefers-color-scheme: light)') : null

const choice = ref<ThemeChoice>(readStored())
const systemTheme = ref<ResolvedTheme>('dark')

function readSystem(): ResolvedTheme {
  return media?.matches ? 'light' : 'dark'
}

systemTheme.value = readSystem()

media?.addEventListener('change', () => {
  systemTheme.value = readSystem()
})

export const resolvedTheme = computed<ResolvedTheme>(() =>
  choice.value === 'system' ? systemTheme.value : choice.value,
)

function apply(theme: ResolvedTheme): void {
  if (typeof document === 'undefined') return
  document.documentElement.dataset['theme'] = theme
}

watch(resolvedTheme, apply, { immediate: true })

export const themeChoice = computed<ThemeChoice>(() => choice.value)

export function setTheme(next: ThemeChoice): void {
  choice.value = next
  try {
    localStorage.setItem(STORAGE_KEY, next)
  } catch {
    /* persistence is best-effort */
  }
}

/** Cycles system -> light -> dark -> system. */
export function cycleTheme(): void {
  const order: ThemeChoice[] = ['system', 'light', 'dark']
  const index = order.indexOf(choice.value)
  setTheme(order[(index + 1) % order.length] as ThemeChoice)
}

export function useTheme() {
  return { choice: themeChoice, resolved: resolvedTheme, setTheme, cycleTheme }
}
