/**
 * Cross-component UI state: sidebar visibility/widths, global search, the
 * context-menu descriptor, and the single active modal. Keeping one `modal`
 * ref means "Esc closes the top dialog" is unambiguous.
 */

import { computed, ref } from 'vue'

const LEFT_KEY = 'linker.leftWidth'
const RIGHT_KEY = 'linker.rightWidth'

function readNumber(key: string, fallback: number): number {
  try {
    const raw = localStorage.getItem(key)
    if (raw) {
      const parsed = Number.parseInt(raw, 10)
      if (Number.isFinite(parsed)) return parsed
    }
  } catch {
    /* ignore */
  }
  return fallback
}

function persist(key: string, value: number): void {
  try {
    localStorage.setItem(key, String(value))
  } catch {
    /* ignore */
  }
}

export const LEFT_MIN = 160
export const LEFT_MAX = 480
export const RIGHT_MIN = 260
export const RIGHT_MAX = 620

const leftVisible = ref(true)
const rightVisible = ref(true)
const leftWidth = ref(readNumber(LEFT_KEY, 236))
const rightWidth = ref(readNumber(RIGHT_KEY, 340))

const searchQuery = ref('')
const searchOpen = ref(false)

/* ---------------- Modal registry ---------------- */

export type ModalKind =
  | 'none'
  | 'new-folder'
  | 'rename'
  | 'move'
  | 'delete'
  | 'import'
  | 'import-conflict'
  | 'save-version'
  | 'restore'
  | 'version-edit'
  | 'tag-settings'
  | 'template-fill'
  | 'version-delete'
  | 'relation'
  | 'target-picker'
  | 'rebind'
  | 'edit-conflict'
  | 'unsaved'
  | 'settings'
  | 'integrity'
  | 'close-project'
  | 'shortcuts'

const modal = ref<ModalKind>('none')

export function openModal(kind: ModalKind): void {
  modal.value = kind
}

export function closeModal(): void {
  modal.value = 'none'
}

/* ---------------- Context menu ---------------- */

export interface ContextMenuTarget {
  /** Entry the menu was opened on; null for empty-space menus. */
  entry: import('@/api/types').Entry | null
  /** Directory the menu acts on (current dir for empty space). */
  dir: string
}

const contextMenu = ref<{ x: number; y: number; target: ContextMenuTarget } | null>(null)

export function openContextMenu(x: number, y: number, target: ContextMenuTarget): void {
  contextMenu.value = { x, y, target }
}

export function closeContextMenu(): void {
  contextMenu.value = null
}

/* ---------------- Sidebar sizing ---------------- */

export function toggleLeft(): void {
  leftVisible.value = !leftVisible.value
}

export function toggleRight(): void {
  rightVisible.value = !rightVisible.value
}

export function setLeftWidth(width: number): void {
  leftWidth.value = Math.min(LEFT_MAX, Math.max(LEFT_MIN, Math.round(width)))
  persist(LEFT_KEY, leftWidth.value)
}

export function setRightWidth(width: number): void {
  rightWidth.value = Math.min(RIGHT_MAX, Math.max(RIGHT_MIN, Math.round(width)))
  persist(RIGHT_KEY, rightWidth.value)
}

export function toggleThemeSide(): void {
  rightVisible.value = !rightVisible.value
}

/* ---------------- Search ---------------- */

export function setSearchQuery(query: string): void {
  searchQuery.value = query
}

export function closeSearch(): void {
  searchOpen.value = false
  searchQuery.value = ''
}

const hasSearch = computed(() => searchQuery.value.trim().length > 0)

export function useUi() {
  return {
    leftVisible,
    rightVisible,
    leftWidth,
    rightWidth,
    modal,
    contextMenu,
    searchQuery,
    searchOpen,
    hasSearch,
    openModal,
    closeModal,
    openContextMenu,
    closeContextMenu,
    toggleLeft,
    toggleRight,
    setLeftWidth,
    setRightWidth,
    setSearchQuery,
    closeSearch,
  }
}

export { leftVisible, rightVisible, leftWidth, rightWidth, modal, contextMenu, searchQuery, searchOpen, hasSearch }
