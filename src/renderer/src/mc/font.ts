import type { McSpan } from '@core/mc-text/mc-text'

/**
 * Minecraft bitmap font cizici.
 *
 * Web fontu taklit etmiyoruz: gercek `ascii.png` / `accented.png` atlaslarindan
 * glyph kesip ciziyoruz ve genislikleri piksellerden olcuyoruz — Minecraft'in
 * kendi kurali bu. Bu yuzden harf araliklari ve metin genisligi birebir tutuyor.
 */

interface ProviderMeta {
  rows: number
  height: number
  ascent: number
}

interface FontData {
  providers: Record<string, ProviderMeta>
  glyphs: Record<string, [string, number, number]>
}

interface Provider {
  img: HTMLImageElement
  /** Hucre genisligi: atlas her zaman 16 sutundur. */
  cellW: number
  /** Hucre yuksekligi: satir sayisi saglayiciya gore degisir, hucreler kare degildir. */
  cellH: number
  /** Glyph'in cizilecegi yukseklik (GUI pikseli). */
  height: number
  /** Taban cizgisine uzaklik. */
  ascent: number
  /** Hucre basina olculmus dolu genislik, anahtar `row,col`. */
  widths: Map<string, number>
}

const BASE_ASCENT = 7
const SPACE_ADVANCE = 4

export class McFont {
  private constructor(
    private readonly providers: Map<string, Provider>,
    private readonly glyphs: Record<string, [string, number, number]>
  ) {}

  static async load(): Promise<McFont> {
    const data = (await fetch('mc-asset://gui/glyphs.json').then((r) => r.json())) as FontData

    const providers = new Map<string, Provider>()
    for (const [name, meta] of Object.entries(data.providers)) {
      const img = await loadImage(`mc-asset://gui/${name}.png`)
      if (!img) continue
      const cellW = img.width / 16
      const cellH = img.height / meta.rows
      providers.set(name, {
        img,
        cellW,
        cellH,
        height: meta.height,
        ascent: meta.ascent,
        widths: measureWidths(img, cellW, cellH, meta.rows)
      })
    }

    return new McFont(providers, data.glyphs)
  }

  private locate(ch: string): { p: Provider; row: number; col: number } | null {
    const entry = this.glyphs[ch]
    if (!entry) return null
    const p = this.providers.get(entry[0])
    if (!p) return null
    return { p, row: entry[1], col: entry[2] }
  }

  /** Bir karakterin ilerleme genisligi, GUI pikseli. */
  advance(ch: string, bold = false): number {
    const extra = bold ? 1 : 0
    if (ch === ' ') return SPACE_ADVANCE + extra
    const found = this.locate(ch)
    if (!found) return SPACE_ADVANCE + extra
    const raw = found.p.widths.get(`${found.row},${found.col}`) ?? 0
    if (raw === 0) return SPACE_ADVANCE + extra
    // Olcum hucre uzayinda; glyph yuksekligine olceklenip 1 piksel bosluk eklenir.
    return Math.ceil((raw * found.p.height) / found.p.cellH) + 1 + extra
  }

  /**
   * Bir satiri verilen genislige sigacak sekilde boler.
   *
   * Minecraft tooltip'leri ekrana sigmayinca sarar; sarmazsak uzun lore
   * satirlari tuvalin disina tasip kesiliyor. Bolme kelime sinirindan yapilir,
   * tek kelime bile sigmiyorsa oldugu gibi birakilir.
   */
  wrap(spans: McSpan[], maxWidth: number): McSpan[][] {
    if (this.measure(spans) <= maxWidth) return [spans]

    const lines: McSpan[][] = []
    let line: McSpan[] = []
    let lineWidth = 0

    for (const span of spans) {
      // Bosluklari koruyarak parcala ki aralik bilgisi kaybolmasin.
      const parts = span.text.split(/(\s+)/).filter((t) => t.length > 0)
      let buffer = ''

      const flushBuffer = (): void => {
        if (buffer.length === 0) return
        line.push({ text: buffer, style: span.style })
        buffer = ''
      }

      for (const part of parts) {
        const partWidth = [...part].reduce(
          (a, c) => a + this.advance(c, span.style.bold === true),
          0
        )

        if (lineWidth + partWidth > maxWidth && lineWidth > 0) {
          flushBuffer()
          if (line.length > 0) lines.push(line)
          line = []
          lineWidth = 0
          if (/^\s+$/.test(part)) continue // satir basindaki boslugu at
        }

        buffer += part
        lineWidth += partWidth
      }
      flushBuffer()
    }

    if (line.length > 0) lines.push(line)
    return lines
  }

  measure(spans: McSpan[]): number {
    let w = 0
    for (const span of spans) {
      for (const ch of span.text) w += this.advance(ch, span.style.bold === true)
    }
    return w
  }

  /** Tek satirlik bir span dizisini cizer. x/y sol-ust kose, GUI pikseli. */
  draw(
    ctx: CanvasRenderingContext2D,
    spans: McSpan[],
    x: number,
    y: number,
    scale: number,
    shadow = true
  ): void {
    if (shadow) this.pass(ctx, spans, x + 1, y + 1, scale, true)
    this.pass(ctx, spans, x, y, scale, false)
  }

  private pass(
    ctx: CanvasRenderingContext2D,
    spans: McSpan[],
    x: number,
    y: number,
    scale: number,
    asShadow: boolean
  ): void {
    let cursor = x

    for (const span of spans) {
      const base = span.style.color ?? '#ffffff'
      const paint = asShadow ? darken(base) : base
      const bold = span.style.bold === true
      const italic = span.style.italic === true
      const start = cursor

      for (const ch of span.text) {
        const found = this.locate(ch)
        if (found && ch !== ' ') {
          const { p, row, col } = found
          // Tum saglayicilar ayni taban cizgisini paylassin diye ascent farki telafi edilir.
          const top = (y + BASE_ASCENT - p.ascent) * scale
          const dw = ((p.cellW * p.height) / p.cellH) * scale
          const dh = p.height * scale
          drawGlyph(ctx, p, row, col, cursor * scale, top, dw, dh, paint, italic)
          if (bold) {
            drawGlyph(ctx, p, row, col, (cursor + 1) * scale, top, dw, dh, paint, italic)
          }
        }
        cursor += this.advance(ch, bold)
      }

      const width = cursor - start
      if (width > 0 && (span.style.strikethrough || span.style.underlined)) {
        ctx.fillStyle = paint
        if (span.style.strikethrough) {
          ctx.fillRect(start * scale, (y + 3) * scale, width * scale, scale)
        }
        if (span.style.underlined) {
          ctx.fillRect(start * scale, (y + 8) * scale, width * scale, scale)
        }
      }
    }
  }
}

/** Bir glyph'i istenen renkte cizer. Atlas beyaz maske oldugu icin source-in ile boyanir. */
function drawGlyph(
  ctx: CanvasRenderingContext2D,
  p: Provider,
  row: number,
  col: number,
  dx: number,
  dy: number,
  dw: number,
  dh: number,
  color: string,
  italic: boolean
): void {
  const bw = Math.ceil(dw)
  const bh = Math.ceil(dh)
  const buf = getScratch(bw, bh)
  const bctx = buf.getContext('2d')!
  bctx.clearRect(0, 0, buf.width, buf.height)
  bctx.imageSmoothingEnabled = false
  bctx.drawImage(p.img, col * p.cellW, row * p.cellH, p.cellW, p.cellH, 0, 0, dw, dh)
  bctx.globalCompositeOperation = 'source-in'
  bctx.fillStyle = color
  bctx.fillRect(0, 0, buf.width, buf.height)
  bctx.globalCompositeOperation = 'source-over'

  ctx.imageSmoothingEnabled = false
  if (italic) {
    ctx.save()
    ctx.translate(dx, dy)
    ctx.transform(1, 0, -0.2, 1, 0, 0)
    ctx.drawImage(buf, 0, 0, bw, bh, 0, 0, dw, dh)
    ctx.restore()
  } else {
    ctx.drawImage(buf, 0, 0, bw, bh, dx, dy, dw, dh)
  }
}

let scratch: HTMLCanvasElement | null = null
function getScratch(w: number, h: number): HTMLCanvasElement {
  if (!scratch) scratch = document.createElement('canvas')
  if (scratch.width < w) scratch.width = w
  if (scratch.height < h) scratch.height = h
  return scratch
}

function darken(hex: string): string {
  const n = parseInt(hex.slice(1), 16)
  const r = Math.floor(((n >> 16) & 255) * 0.25)
  const g = Math.floor(((n >> 8) & 255) * 0.25)
  const b = Math.floor((n & 255) * 0.25)
  return `#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')}`
}

/** Atlastaki her hucrenin dolu genisligini olcer (en sagdaki opak sutun + 1). */
function measureWidths(
  img: HTMLImageElement,
  cellW: number,
  cellH: number,
  rows: number
): Map<string, number> {
  const canvas = document.createElement('canvas')
  canvas.width = img.width
  canvas.height = img.height
  const ctx = canvas.getContext('2d', { willReadFrequently: true })!
  ctx.imageSmoothingEnabled = false
  ctx.drawImage(img, 0, 0)
  const { data } = ctx.getImageData(0, 0, img.width, img.height)

  const widths = new Map<string, number>()
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < 16; col++) {
      let last = -1
      for (let x = cellW - 1; x >= 0; x--) {
        let opaque = false
        for (let y = 0; y < cellH; y++) {
          const px = col * cellW + x
          const py = row * cellH + y
          if (data[(py * img.width + px) * 4 + 3]! > 0) {
            opaque = true
            break
          }
        }
        if (opaque) {
          last = x
          break
        }
      }
      widths.set(`${row},${col}`, last + 1)
    }
  }
  return widths
}

export function loadImage(src: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image()
    // Protokol CORS header'i donuyor; bu olmadan atlas canvas'i "tainted"
    // yapar ve glyph genisligi olcumu (getImageData) calismaz.
    img.crossOrigin = 'anonymous'
    img.onload = () => resolve(img)
    img.onerror = () => resolve(null)
    img.src = src
  })
}
