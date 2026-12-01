/**
 * Project-relative path helpers.
 * The API only speaks project-relative paths, so every path here is relative
 * and uses forward slashes. Root is the empty string.
 */

/** Normalize to forward slashes, strip leading/trailing slashes and `.` segments. */
export function normalizeRelPath(path: string): string {
  const parts = path
    .replace(/\\/g, '/')
    .split('/')
    .filter((segment) => segment.length > 0 && segment !== '.')
  const out: string[] = []
  for (const segment of parts) {
    if (segment === '..') {
      out.pop()
      continue
    }
    out.push(segment)
  }
  return out.join('/')
}

/** Parent directory; the root's parent is the root itself. */
export function dirname(path: string): string {
  const normalized = normalizeRelPath(path)
  if (!normalized) return ''
  const index = normalized.lastIndexOf('/')
  return index === -1 ? '' : normalized.slice(0, index)
}

/** Final path segment. */
export function basename(path: string): string {
  const normalized = normalizeRelPath(path)
  if (!normalized) return ''
  const index = normalized.lastIndexOf('/')
  return index === -1 ? normalized : normalized.slice(index + 1)
}

/** Extension including the dot, lowercased; '' when there is none. */
export function extname(path: string): string {
  const name = basename(path)
  const index = name.lastIndexOf('.')
  if (index <= 0) return ''
  return name.slice(index).toLowerCase()
}

/** Join relative segments, ignoring empty parts. */
export function joinRel(...segments: Array<string | null | undefined>): string {
  return normalizeRelPath(segments.filter((part): part is string => !!part).join('/'))
}

/** True when `child` is `parent` itself or sits below it. */
export function isWithin(parent: string, child: string): boolean {
  const p = normalizeRelPath(parent)
  const c = normalizeRelPath(child)
  if (p === '') return true
  return c === p || c.startsWith(`${p}/`)
}

/** Breadcrumb segments from the root down to `path`. */
export function breadcrumbs(path: string): Array<{ name: string; path: string }> {
  const normalized = normalizeRelPath(path)
  if (!normalized) return []
  const segments = normalized.split('/')
  const out: Array<{ name: string; path: string }> = []
  let acc = ''
  for (const segment of segments) {
    acc = acc ? `${acc}/${segment}` : segment
    out.push({ name: segment, path: acc })
  }
  return out
}

/**
 * Relative URL path from the directory of `fromFile` to `targetPath`.
 * Used to build portable Markdown links that external editors can resolve.
 */
export function relativePathFrom(fromFileDir: string, targetPath: string): string {
  const fromParts = normalizeRelPath(fromFileDir).split('/').filter(Boolean)
  const toParts = normalizeRelPath(targetPath).split('/').filter(Boolean)
  let common = 0
  while (common < fromParts.length && common < toParts.length && fromParts[common] === toParts[common]) {
    common += 1
  }
  const up = new Array(fromParts.length - common).fill('..') as string[]
  const down = toParts.slice(common)
  const joined = [...up, ...down].join('/')
  return joined || basename(targetPath)
}

/**
 * Encodes a relative path for use inside a Markdown link destination.
 *
 * A bare (angle-bracket-free) destination may not contain a literal space
 * (CommonMark), so spaces stay as `%20`. Parentheses must also be encoded or
 * the destination closes early.
 */
export function encodeMarkdownPath(relativePath: string): string {
  return relativePath
    .split('/')
    .map((segment) => encodeURIComponent(segment))
    .join('/')
    .replace(/\(/g, '%28')
    .replace(/\)/g, '%29')
}

/** Splits a project-relative path into its segments (root yields []). */
export function pathSegments(path: string): string[] {
  return normalizeRelPath(path).split('/').filter(Boolean)
}
