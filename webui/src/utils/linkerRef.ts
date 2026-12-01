/**
 * Markdown inline-reference encoding (docs/DATA_FORMAT.md §5).
 *
 * Shape: a standard Markdown link or image whose *title* carries `linker:`
 * metadata, so external editors and GitHub still render it while Linker keeps a
 * stable asset/version identity:
 *
 *   ![名称](../../视觉设定/Q版设定.png "linker:a=<assetId> v=<versionId> n=名称")
 *   [名称](../../音视频/参考视频.mp4 "linker:a=<assetId>")
 *
 * This module only parses and serializes that syntax; nothing here touches the
 * network or the DOM.
 */

import { encodeMarkdownPath, relativePathFrom } from './path'

export interface LinkerRefMeta {
  /** Asset UUID (stable identity). */
  assetId: string | null
  /** Version UUID; null means "the working file" (file-level reference). */
  versionId: string | null
  /** Optional human-readable name shown when the target is missing. */
  name: string | null
}

export interface ParsedLinkerTitle extends LinkerRefMeta {
  /** True when the title carried a `linker:` prefix at all. */
  isLinker: boolean
}

const LINKER_PREFIX = 'linker:'

/** Parses a Markdown title string into structured linker metadata. */
export function parseLinkerTitle(title: string | null | undefined): ParsedLinkerTitle {
  const empty: ParsedLinkerTitle = { isLinker: false, assetId: null, versionId: null, name: null }
  if (!title) return empty
  const trimmed = title.trim()
  if (!trimmed.toLowerCase().startsWith(LINKER_PREFIX)) return empty

  const body = trimmed.slice(LINKER_PREFIX.length)
  const result: ParsedLinkerTitle = { isLinker: true, assetId: null, versionId: null, name: null }

  // Values may contain spaces (e.g. n=Q版设定 v2), so tokens are re-joined until
  // the next recognised `k=` boundary.
  const tokenPattern = /([avn])\s*=\s*/gi
  const marks: Array<{ key: string; start: number; valueStart: number }> = []
  let match: RegExpExecArray | null
  while ((match = tokenPattern.exec(body)) !== null) {
    marks.push({
      key: match[1].toLowerCase(),
      start: match.index,
      valueStart: match.index + match[0].length,
    })
  }
  // Only treat `k=` as a boundary when it starts a token (start of string or
  // preceded by whitespace) — avoids splitting `n=名字` on a stray letter.
  const boundaries = marks.filter((mark) => mark.start === 0 || /\s/.test(body[mark.start - 1] ?? ' '))
  for (let index = 0; index < boundaries.length; index += 1) {
    const current = boundaries[index]
    const next = boundaries[index + 1]
    const value = body.slice(current.valueStart, next ? next.start : body.length).trim()
    if (!value) continue
    if (current.key === 'a') result.assetId = value
    else if (current.key === 'v') result.versionId = value
    else if (current.key === 'n') result.name = value
  }
  return result
}

/** Serializes metadata into a Markdown title string. */
export function buildLinkerTitle(meta: LinkerRefMeta): string {
  const parts: string[] = []
  if (meta.assetId) parts.push(`a=${meta.assetId}`)
  if (meta.versionId) parts.push(`v=${meta.versionId}`)
  if (meta.name) parts.push(`n=${escapeTitleValue(meta.name)}`)
  return `${LINKER_PREFIX}${parts.join(' ')}`
}

/** Titles cannot contain unescaped double quotes or newlines. */
export function escapeTitleValue(value: string): string {
  return value.replace(/["\\]/g, ' ').replace(/\s+/g, ' ').trim()
}

export interface BuildRefInput {
  /** Directory of the Markdown file that will contain the reference. */
  fromDir: string
  /** Project-relative path of the target file. */
  targetPath: string
  /** Display text shown to the reader. */
  label: string
  meta: LinkerRefMeta
  /** Images use `![]()`, everything else `[]()`. */
  isImage: boolean
}

/**
 * Builds the full Markdown snippet for an inline reference, computing the
 * relative path from the enclosing file's directory.
 */
export function buildReference(input: BuildRefInput): string {
  const relative = encodeMarkdownPath(relativePathFrom(input.fromDir, input.targetPath))
  const label = input.label.replace(/[[\]]/g, ' ').trim() || input.targetPath
  const title = buildLinkerTitle(input.meta)
  const bang = input.isImage ? '!' : ''
  return `${bang}[${label}](${relative} "${title}")`
}

export interface DetectedLink {
  /** Raw Markdown destination as written. */
  href: string
  /** Title attribute verbatim, if any. */
  title: string | null
  /** Alt/link text. */
  label: string
  isImage: boolean
}

/**
 * Scans Markdown source for link/image occurrences.
 * Implemented as a small hand-rolled scanner instead of a regex because nested
 * brackets in alt text are legal and a regex silently drops them.
 */
export function scanMarkdownLinks(source: string): DetectedLink[] {
  const out: DetectedLink[] = []
  let index = 0
  const length = source.length

  while (index < length) {
    const char = source[index]
    if (char !== '[') {
      index += 1
      continue
    }
    const isImage = index > 0 && source[index - 1] === '!'
    const closingBracket = findMatching(source, index, '[', ']')
    if (closingBracket === -1 || source[closingBracket + 1] !== '(') {
      index += 1
      continue
    }
    const closingParen = findMatching(source, closingBracket + 1, '(', ')')
    if (closingParen === -1) {
      index += 1
      continue
    }
    const label = source.slice(index + 1, closingBracket)
    const inner = source.slice(closingBracket + 2, closingParen)
    const { href, title } = splitDestination(inner)
    if (href) {
      out.push({ href, title, label, isImage })
    }
    index = closingParen + 1
  }
  return out
}

function findMatching(source: string, openIndex: number, open: string, close: string): number {
  let depth = 0
  for (let index = openIndex; index < source.length; index += 1) {
    const char = source[index]
    if (char === '\\') {
      index += 1
      continue
    }
    if (char === open) depth += 1
    else if (char === close) {
      depth -= 1
      if (depth === 0) return index
    }
  }
  return -1
}

function splitDestination(inner: string): { href: string; title: string | null } {
  const trimmed = inner.trim()
  if (!trimmed) return { href: '', title: null }
  // <url> form
  if (trimmed.startsWith('<')) {
    const end = trimmed.indexOf('>')
    if (end !== -1) {
      const rest = trimmed.slice(end + 1).trim()
      return { href: trimmed.slice(1, end), title: extractTitle(rest) }
    }
  }
  const firstQuote = findTitleStart(trimmed)
  if (firstQuote === -1) return { href: trimmed, title: null }
  return {
    href: trimmed.slice(0, firstQuote).trim(),
    title: extractTitle(trimmed.slice(firstQuote).trim()),
  }
}

/** Index of the opening quote of a trailing title, or -1. */
function findTitleStart(value: string): number {
  for (let index = 1; index < value.length; index += 1) {
    const char = value[index]
    if ((char === '"' || char === "'") && /\s/.test(value[index - 1] ?? '')) return index
  }
  return -1
}

function extractTitle(value: string): string | null {
  if (!value) return null
  const open = value[0]
  if (open === '"' || open === "'") {
    const end = value.lastIndexOf(open)
    if (end > 0) return value.slice(1, end)
  }
  if (open === '(') {
    const end = value.lastIndexOf(')')
    if (end > 0) return value.slice(1, end)
  }
  return value
}

/** True when a href is a remote or otherwise disallowed resource. */
export function isExternalHref(href: string): boolean {
  const value = href.trim().toLowerCase()
  if (!value) return false
  if (value.startsWith('//')) return true
  if (/^[a-z][a-z0-9+.-]*:/.test(value)) {
    // Allow only no scheme at all; `linker:` never appears in href.
    return !value.startsWith('data:image/')
  }
  return false
}
