import { LEGACY_COLORS, LEGACY_FORMATS, NAMED_COLORS } from './colors'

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

type FormatKey = 'bold' | 'italic' | 'underlined' | 'strikethrough' | 'obfuscated'

const HEX_AMP = /^[&§]#([0-9a-fA-F]{6})/
const HEX_BRACE = /^\{#([0-9a-fA-F]{6})\}/
const TAG = /^<\/?([a-zA-Z0-9_#:-]+)>/

const TAG_FORMATS: Readonly<Record<string, FormatKey>> = {
  bold: 'bold',
  b: 'bold',
  italic: 'italic',
  i: 'italic',
  em: 'italic',
  underlined: 'underlined',
  u: 'underlined',
  strikethrough: 'strikethrough',
  st: 'strikethrough',
  obfuscated: 'obfuscated',
  obf: 'obfuscated'
}

/** Iki hex rengi arasinda dogrusal ara deger. t 0..1 arasina kirpilir. */
export function interpolateHex(from: string, to: string, t: number): string {
  // Renk secicisi ham kullanici girdisi besliyor; bozuk girdi `#nannannan`
  // uretip "cikti her zaman kucuk harf #rrggbb" degismezini sessizce bozuyordu.
  const HEX6 = /^#[0-9a-f]{6}$/i
  for (const [name, hex] of [['from', from], ['to', to]] as const) {
    if (!HEX6.test(hex)) {
      throw new Error(`interpolateHex: gecersiz ${name} rengi: ${JSON.stringify(hex)}`)
    }
  }
  const clamped = Math.min(1, Math.max(0, t))
  const parse = (hex: string): [number, number, number] => [
    parseInt(hex.slice(1, 3), 16),
    parseInt(hex.slice(3, 5), 16),
    parseInt(hex.slice(5, 7), 16)
  ]
  const [r1, g1, b1] = parse(from)
  const [r2, g2, b2] = parse(to)
  const mix = (a: number, b: number): string =>
    Math.round(a + (b - a) * clamped)
      .toString(16)
      .padStart(2, '0')
  return `#${mix(r1, r2)}${mix(g1, g2)}${mix(b1, b2)}`
}

/** Bir renk belirtecini (`red`, `#ff0000`) hex'e cevirir; taninmazsa null. */
function resolveColor(token: string): string | null {
  const lower = token.toLowerCase()
  if (/^#[0-9a-f]{6}$/.test(lower)) return lower
  return NAMED_COLORS[lower] ?? null
}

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

interface GradientFrame {
  from: string
  to: string
  spans: McSpan[]
}

/**
 * Minecraft bicimlendirilmis metni stil span'larina ayirir.
 *
 * Desteklenen sozdizimi:
 * - legacy: `&a`, `§a`, bicim `&l&o&n&m&k`, sifirlama `&r`
 * - hex: `&#rrggbb`, `{#rrggbb}`
 * - MiniMessage: `<red>`, `<#rrggbb>`, `<bold>`, kapanislar, `<reset>`,
 *   `<gradient:a:b>...</gradient>`
 *
 * Taninmayan tag'ler (ornegin `<shift:-48>`) duz metin olarak birakilir.
 */
export function parseMcText(input: string): McSpan[] {
  const spans: McSpan[] = []
  const styleStack: McStyle[] = []
  let style: McStyle = {}
  let buffer = ''
  let gradient: GradientFrame | null = null
  let i = 0

  const target = (): McSpan[] => (gradient ? gradient.spans : spans)

  const flush = (): void => {
    if (buffer.length > 0) {
      target().push({ text: buffer, style: cloneStyle(style) })
      buffer = ''
    }
  }

  const closeGradient = (): void => {
    if (!gradient) return
    flush()
    const chars: McSpan[] = []
    for (const span of gradient.spans) {
      for (const ch of span.text) chars.push({ text: ch, style: span.style })
    }
    const n = chars.length
    chars.forEach((ch, idx) => {
      const t = n <= 1 ? 0 : idx / (n - 1)
      spans.push({
        text: ch.text,
        style: { ...ch.style, color: interpolateHex(gradient!.from, gradient!.to, t) }
      })
    })
    gradient = null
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

    if (rest.startsWith('<gradient:')) {
      const end = rest.indexOf('>')
      if (end !== -1) {
        const parts = rest.slice('<gradient:'.length, end).split(':')
        const from = parts[0] ? resolveColor(parts[0]) : null
        const to = parts[1] ? resolveColor(parts[1]) : null
        if (from && to && !gradient) {
          flush()
          gradient = { from, to, spans: [] }
          i += end + 1
          continue
        }
      }
    }

    if (rest.startsWith('</gradient>')) {
      closeGradient()
      i += '</gradient>'.length
      continue
    }

    const tag = TAG.exec(rest)
    if (tag) {
      const name = tag[1]!.toLowerCase()
      const closing = rest.startsWith('</')

      if (name === 'reset' && !closing) {
        flush()
        style = {}
        styleStack.length = 0
        i += tag[0].length
        continue
      }

      const color = resolveColor(name)
      const format = TAG_FORMATS[name]

      if (color || format) {
        flush()
        if (closing) {
          style = styleStack.pop() ?? {}
        } else {
          styleStack.push(cloneStyle(style))
          style = cloneStyle(style)
          if (color) style.color = color
          if (format) style[format] = true
        }
        i += tag[0].length
        continue
      }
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
        styleStack.length = 0
        i += 2
        continue
      }
    }

    buffer += ch
    i += 1
  }

  closeGradient()
  flush()
  return spans
}
