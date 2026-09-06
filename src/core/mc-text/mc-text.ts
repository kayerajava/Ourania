import { LEGACY_COLORS, LEGACY_FORMATS } from './colors'

export interface McStyle {
  color?: string
  bold?: boolean
  italic?: boolean
  underlined?: boolean
  strikethrough?: boolean
  obfuscated?: boolean
}

export interface McSpan {
  text: string
  style: McStyle
}

const HEX_AMP = /^[&§]#([0-9a-fA-F]{6})/
const HEX_BRACE = /^\{#([0-9a-fA-F]{6})\}/

/** Stil nesnesini kopyalar; undefined alanlar hic yazilmaz. */
function cloneStyle(s: McStyle): McStyle {
  const out: McStyle = {}
  if (s.color !== undefined) out.color = s.color
  if (s.bold) out.bold = true
  if (s.italic) out.italic = true
  if (s.underlined) out.underlined = true
  if (s.strikethrough) out.strikethrough = true
  if (s.obfuscated) out.obfuscated = true
  return out
}

/**
 * Minecraft bicimlendirilmis metni stil span'larina ayirir.
 *
 * Desteklenen sozdizimi: legacy `&a` / `§a`, bicim kodlari `&l&o&n&m&k`,
 * sifirlama `&r`, hex `&#rrggbb` ve `{#rrggbb}`.
 */
export function parseMcText(input: string): McSpan[] {
  const spans: McSpan[] = []
  let style: McStyle = {}
  let buffer = ''
  let i = 0

  const flush = (): void => {
    if (buffer.length > 0) {
      spans.push({ text: buffer, style: cloneStyle(style) })
      buffer = ''
    }
  }

  while (i < input.length) {
    const rest = input.slice(i)

    const braceHex = HEX_BRACE.exec(rest)
    if (braceHex) {
      flush()
      style = { color: `#${braceHex[1]!.toLowerCase()}` }
      i += braceHex[0].length
      continue
    }

    const ampHex = HEX_AMP.exec(rest)
    if (ampHex) {
      flush()
      style = { color: `#${ampHex[1]!.toLowerCase()}` }
      i += ampHex[0].length
      continue
    }

    const ch = input[i]!
    if ((ch === '&' || ch === '§') && i + 1 < input.length) {
      const code = input[i + 1]!.toLowerCase()

      if (code in LEGACY_COLORS) {
        flush()
        style = { color: LEGACY_COLORS[code]! }
        i += 2
        continue
      }

      if (code in LEGACY_FORMATS) {
        flush()
        style = cloneStyle(style)
        style[LEGACY_FORMATS[code]!] = true
        i += 2
        continue
      }

      if (code === 'r') {
        flush()
        style = {}
        i += 2
        continue
      }
    }

    buffer += ch
    i += 1
  }

  flush()
  return spans
}
