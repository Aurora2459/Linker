/** Tag catalogue for typeahead, chips, and the browser toolbar filter. */

import { computed, ref } from 'vue'
import * as api from '@/api/client'
import type { Tag, UpdateTagBody } from '@/api/types'
import { reportError } from './toast'

const tags = ref<Tag[]>([])
const loading = ref(false)
let loaded = false

const tagNames = computed<string[]>(() => tags.value.map((tag) => tag.name))

export async function loadTags(force = false): Promise<void> {
  if (loaded && !force) return
  loading.value = true
  try {
    tags.value = await api.getTags()
    loaded = true
  } catch (cause) {
    reportError(cause)
  } finally {
    loading.value = false
  }
}

/** Matches existing tags for the typeahead; keeps exact-name creation explicit. */
export function suggestTags(query: string, limit = 8): Tag[] {
  const needle = query.trim().toLowerCase()
  if (!needle) return tags.value.slice(0, limit)
  return tags.value.filter((tag) => tag.name.toLowerCase().includes(needle)).slice(0, limit)
}

export function hasTag(name: string): boolean {
  const needle = name.trim().toLowerCase()
  return tags.value.some((tag) => tag.name.toLowerCase() === needle)
}

export async function createTag(name: string): Promise<Tag | null> {
  const trimmed = name.trim()
  if (!trimmed) return null
  try {
    const tag = await api.createTag(trimmed)
    await loadTags(true)
    return tag
  } catch (cause) {
    reportError(cause)
    return null
  }
}

/** Renames and/or recolours a tag, then forces the catalogue to reload. */
export async function updateTag(id: string, body: UpdateTagBody): Promise<Tag | null> {
  try {
    const tag = await api.updateTag(id, body)
    await loadTags(true)
    return tag
  } catch (cause) {
    reportError(cause)
    return null
  }
}

export async function deleteTag(id: string): Promise<boolean> {
  try {
    await api.deleteTag(id)
    await loadTags(true)
    return true
  } catch (cause) {
    reportError(cause)
    return false
  }
}

/** Name → colour for the loaded catalogue; entries only carry tag names. */
const colorByName = computed<Map<string, string>>(() => {
  const map = new Map<string, string>()
  for (const tag of tags.value) {
    if (tag.color) map.set(tag.name, tag.color)
  }
  return map
})

/**
 * Colour of a tag by name, or null when the tag has none / is unknown.
 *
 * Entries and asset details carry tag *names* only (API.md §4), so chips look
 * the colour up here instead of changing those payloads. A null result means
 * "keep the existing theme appearance", never "grey it out".
 */
export function tagColor(name: string): string | null {
  return colorByName.value.get(name) ?? null
}

/**
 * Inline style for a coloured tag chip, or null when the tag has no colour.
 *
 * The fill is a light tint of the swatch and the text is mixed towards
 * `--fg-strong`, so contrast follows the active theme instead of the raw
 * colour and every chip stays readable. Chips keep their own padding/border/
 * font-size; only these three properties are borrowed from the tag.
 */
export function tagChipStyle(name: string): Record<string, string> | null {
  return tagChipStyleForColor(tagColor(name))
}

/** Same treatment with an explicit colour, for previews before a tag exists. */
export function tagChipStyleForColor(color: string | null): Record<string, string> | null {
  if (!color) return null
  // The fill mixes against the panel colour rather than `transparent`: a pale
  // tag colour at 16% over a dark panel differs from its own background by only
  // ~20/255, which reads as "no colour at all". Mixing against `--bg-panel`
  // keeps the tint tied to the theme while staying visible for pale hues, and
  // the border carries the full-strength colour so the tag is identifiable at a
  // glance even when the fill is subtle.
  return {
    background: `color-mix(in srgb, ${color} 28%, var(--bg-panel))`,
    border: `1px solid color-mix(in srgb, ${color} 70%, var(--bg-panel))`,
    color: `color-mix(in srgb, ${color} 62%, var(--fg-strong))`,
  }
}

/** Inline style for a small colour dot / swatch, or null when uncategorised. */
export function tagSwatchStyle(name: string): Record<string, string> | null {
  const color = tagColor(name)
  return color ? { background: color } : null
}

/** Tag list with usage counts for the filter menu. */
export const tagList = computed<Tag[]>(() =>
  [...tags.value].sort((a, b) => (b.count ?? 0) - (a.count ?? 0) || a.name.localeCompare(b.name)),
)

export function useTags() {
  return {
    tags,
    tagList,
    tagNames,
    loading,
    loadTags,
    suggestTags,
    hasTag,
    createTag,
    updateTag,
    deleteTag,
    tagColor,
    tagChipStyle,
    tagSwatchStyle,
  }
}
