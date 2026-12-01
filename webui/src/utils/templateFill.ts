/**
 * Fillable Markdown templates ("模板填充").
 *
 * A document opts in with front-matter, declares named slots anywhere in the
 * body, and each slot carries the options the reader can pick from. Nothing here
 * writes to disk: the caller renders a filled copy and puts it on the clipboard,
 * so the source document is never modified.
 *
 * Syntax (chosen to stay readable as plain Markdown):
 *
 * ```markdown
 * ---
 * linker-template: true
 * ---
 *
 * 这是测试选项：[标签|这是问题标题]
 * ...
 * [/标签]
 *   - 选项1：a
 *   - 选项2：b
 *   - 选项3：[自定义]
 * ```
 *
 * - `[标签|标题]` opens a block; `[/标签]` closes it. The `标签` is the slot id.
 * - Inside the block, `- 名称：内容` is one option (full-width or ASCII colon).
 * - An option whose content is `[自定义]` asks the user to type something.
 * - `模式：单选` / `模式：多选` inside the block sets the mode; the default is
 *   single choice, since that is the common case and the safer default.
 */

export type SlotMode = 'single' | 'multi'

export interface TemplateOption {
  /** Stable id within its slot, used as the form value. */
  id: string
  label: string
  /** Literal text substituted into the document. */
  text: string
  /** Ask the user to type the text instead of using `text`. */
  custom: boolean
}

export interface TemplateSlot {
  id: string
  title: string
  mode: SlotMode
  options: TemplateOption[]
  /** Byte range of the whole block, so it can be replaced wholesale. */
  start: number
  end: number
  /** Text in the document that stands in for this slot's answer. */
  placeholder: string
}

export interface TemplateDoc {
  /** Body with the front-matter removed. */
  body: string
  slots: TemplateSlot[]
}

const FRONT_MATTER = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/
const MARKER = /linker-template\s*:\s*true/i
const OPEN = /\[标签\|([^\]]+)\]/g
const CLOSE = /\[\/标签\]/
const OPTION = /^\s*[-*]\s*([^：:]+)[：:]\s*(.+?)\s*$/
const MODE = /^\s*模式\s*[：:]\s*(单选|多选)\s*$/
const CUSTOM = /^\[\s*自定义\s*\]$/

/** True when the document declares template support in its front-matter. */
export function isTemplate(text: string): boolean {
  const stripped = text.replace(/^\uFEFF/, '')
  const m = FRONT_MATTER.exec(stripped)
  return !!m && MARKER.test(m[1] ?? '')
}

/**
 * Parses a template document.
 *
 * Unterminated or malformed blocks are skipped rather than throwing: a document
 * a user is still editing should not break the reader, and a template with no
 * usable slots simply does not offer the fill action.
 */
export function parseTemplate(raw: string): TemplateDoc {
  const text = raw.replace(/^\uFEFF/, '')
  const fm = FRONT_MATTER.exec(text)
  const offset = fm ? fm[0].length : 0
  const body = text.slice(offset)
  const slots: TemplateSlot[] = []

  // A fresh regex per call: `OPEN` is module-level and stateful (`g`), so a
  // shared instance would carry `lastIndex` across documents.
  const openRe = new RegExp(OPEN.source, 'g')
  let open: RegExpExecArray | null
  while ((open = openRe.exec(body)) !== null) {
    const id = (open[1] ?? '').trim()
    if (!id) {
      openRe.lastIndex = open.index + 1
      continue
    }
    const rest = body.slice(open.index + open[0].length)
    const closeRel = CLOSE.exec(rest)
    if (!closeRel) break // no terminator: ignore the remainder
    const inner = rest.slice(0, closeRel.index)
    const end = open.index + open[0].length + closeRel.index + closeRel[0].length

    const options: TemplateOption[] = []
    let mode: SlotMode = 'single'
    for (const line of inner.split(/\r?\n/)) {
      const modeHit = MODE.exec(line)
      if (modeHit) {
        mode = modeHit[1] === '多选' ? 'multi' : 'single'
        continue
      }
      const opt = OPTION.exec(line)
      if (!opt) continue
      const label = (opt[1] ?? '').trim()
      const content = (opt[2] ?? '').trim()
      if (!label) continue
      const custom = CUSTOM.test(content)
      options.push({
        id: `${id}-${options.length}`,
        label,
        text: custom ? '' : content,
        custom,
      })
    }

    if (options.length > 0) {
      slots.push({
        id,
        title: id,
        mode,
        options,
        start: offset + open.index,
        end: offset + end,
        placeholder: body.slice(open.index, open.index + open[0].length),
      })
    }
    openRe.lastIndex = open.index + open[0].length + closeRel.index + closeRel[0].length
  }

  // `body` keeps the front-matter so slot offsets stay absolute; the renderer
  // strips it, because it describes the template rather than the result.
  return { body: text, slots }
}

/** Answers keyed by slot id: chosen option ids, plus typed text for custom ones. */
export type TemplateAnswers = Record<string, { picked: string[]; custom: Record<string, string> }>

/**
 * Produces the filled document.
 *
 * Every block is replaced by the chosen option texts joined with `、`, and the
 * front-matter is dropped (it describes the template, not the result). Slots the
 * user left empty are removed entirely so the output never contains leftovers.
 */
export function renderTemplate(doc: TemplateDoc, answers: TemplateAnswers): string {
  let out = doc.body
  // Replace from the end so earlier offsets stay valid.
  const ordered = [...doc.slots].sort((a, b) => b.start - a.start)
  for (const slot of ordered) {
    const answer = answers[slot.id]
    const parts: string[] = []
    if (answer) {
      for (const optionId of answer.picked) {
        const option = slot.options.find((o) => o.id === optionId)
        if (!option) continue
        const value = option.custom ? (answer.custom[optionId] ?? '').trim() : option.text
        if (value) parts.push(value)
      }
    }
    const replacement = parts.join('、')
    out = out.slice(0, slot.start) + replacement + out.slice(slot.end)
  }
  // Drop the template front-matter: it is a declaration for Linker, not content
  // the reader wants pasted into their document.
  out = out.replace(FRONT_MATTER, '')
  return out.replace(/^\s*\n/, '').trimEnd() + '\n'
}
