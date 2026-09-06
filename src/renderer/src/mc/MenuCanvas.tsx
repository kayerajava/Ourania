import { useEffect, useMemo, useRef, useState } from 'react'
import { parseMcText } from '@core/mc-text/mc-text'
import type { MenuItemModel, MenuModel } from '@core/menu-model/menu-model'
import { McFont, loadImage } from './font'

/** GUI pikselinden ekran pikseline olcek. */
const SCALE = 3
const GUI_W = 176
const SLOT_PITCH = 18
const TITLE_COLOR = '#404040'
/** Tooltip tuvalin icinde kalabilsin diye eklenen pay. */
const PAD_X = 16
const PAD_Y = 44

interface Assets {
  font: McFont
  chest: HTMLImageElement | null
  textureMap: Record<string, string>
}

/**
 * Minecraft'in klasik tooltip cercevesi.
 *
 * Arka plan #100010 (alpha 240), kenarlik 1 piksel ve ustten alta
 * #5000ff -> #28007f dikey gradyan. Bu, oyuncunun tanidigi gorunum.
 */
function tooltipFrame(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  scale: number
): void {
  const px = (v: number): number => Math.round(v * scale)
  const rect = (rx: number, ry: number, rw: number, rh: number, fill: string): void => {
    ctx.fillStyle = fill
    ctx.fillRect(px(rx), px(ry), px(rw), px(rh))
  }

  rect(x, y, w, h, 'rgba(16,0,16,0.94)')

  // Sol ve sag kenarlarda dikey gradyan, ust ve altta duz uclar.
  const grad = ctx.createLinearGradient(0, px(y + 1), 0, px(y + h - 1))
  grad.addColorStop(0, 'rgba(80,0,255,0.31)')
  grad.addColorStop(1, 'rgba(40,0,127,0.31)')
  ctx.fillStyle = grad
  ctx.fillRect(px(x), px(y + 1), px(1), px(h - 2))
  ctx.fillRect(px(x + w - 1), px(y + 1), px(1), px(h - 2))
  rect(x, y, w, 1, 'rgba(80,0,255,0.31)')
  rect(x, y + h - 1, w, 1, 'rgba(40,0,127,0.31)')
}

/** `nexo-copper_rod`, `minecraft:stone` gibi degerleri item id'sine indirger. */
function itemId(material: string): string {
  let bare = material
  if (bare.includes(':')) bare = bare.slice(bare.indexOf(':') + 1)
  if (bare.includes('-')) bare = bare.slice(bare.indexOf('-') + 1)
  return bare.toLowerCase()
}

const textureCache = new Map<string, HTMLImageElement | null>()

/**
 * Bir materyalin texture'ini yukler.
 *
 * Once cikarma aninda uretilen model->texture tablosuna bakilir; blok
 * itemlarinin texture'i id'siyle ayni adi tasimadigi icin (ornegin
 * `gray_stained_glass_pane` -> `block/gray_stained_glass`) tablo sart.
 */
async function loadTexture(
  material: string,
  map: Record<string, string>
): Promise<HTMLImageElement | null> {
  const id = itemId(material)
  const cached = textureCache.get(id)
  if (cached !== undefined) return cached

  const mapped = map[id]
  let img: HTMLImageElement | null = null
  if (mapped) img = await loadImage(`mc-asset://${mapped}.png`)
  if (!img) img = await loadImage(`mc-asset://item/${id}.png`)
  if (!img) img = await loadImage(`mc-asset://block/${id}.png`)
  // Cozulemeyenler (ornegin `head-<isim>`) Minecraft'in kendi eksik-texture
  // desenini alir: o item sunucunun resource pack'inden geliyor demektir.

  textureCache.set(id, img)
  return img
}

interface Props {
  model: MenuModel
  selectedKey: string | null
  onSelect: (key: string | null) => void
}

export default function MenuCanvas({ model, selectedKey, onSelect }: Props): React.ReactElement {
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const [assets, setAssets] = useState<Assets | null>(null)
  const [assetError, setAssetError] = useState<string | null>(null)
  const [hover, setHover] = useState<{ slot: number; gx: number; gy: number } | null>(null)
  const [texturesReady, setTexturesReady] = useState(0)

  const rows = Math.max(1, Math.ceil(model.size / 9))
  const guiH = 17 + rows * SLOT_PITCH + 7

  // Model her render'da yeni bir nesne; efektin bagimliligi sabit bir anahtar olmali.
  const materialKey = useMemo(
    () => model.items.map((i) => i.material).join('|'),
    [model.items]
  )

  useEffect(() => {
    let alive = true
    void (async () => {
      const status = await window.ourania.prepareAssets()
      if (!alive) return
      if (!status.ready) {
        setAssetError(status.error ?? 'Minecraft assetleri hazirlanamadi')
        return
      }
      const [font, chest, textureMap] = await Promise.all([
        McFont.load(),
        loadImage('mc-asset://gui/generic_54.png'),
        fetch('mc-asset://gui/textures.json').then(
          (r) => r.json() as Promise<Record<string, string>>
        )
      ])
      if (alive) setAssets({ font, chest, textureMap })
    })()
    return () => {
      alive = false
    }
  }, [])

  useEffect(() => {
    if (!assets) return
    let alive = true
    void (async () => {
      await Promise.all(model.items.map((i) => loadTexture(i.material, assets.textureMap)))
      if (alive) setTexturesReady((n) => n + 1)
    })()
    return () => {
      alive = false
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [assets, materialKey])

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || !assets) return
    const ctx = canvas.getContext('2d')
    if (!ctx) return

    canvas.width = (GUI_W + PAD_X * 2) * SCALE
    canvas.height = (guiH + PAD_Y) * SCALE
    ctx.imageSmoothingEnabled = false
    ctx.clearRect(0, 0, canvas.width, canvas.height)
    ctx.save()
    ctx.translate(PAD_X * SCALE, 0)

    const bySlot = new Map<number, MenuItemModel>()
    for (const item of model.items) for (const s of item.slots) bySlot.set(s, item)

    // Sandik paneli: ust bolum (baslik + slotlar) + alt kenar seridi.
    if (assets.chest) {
      const topH = 17 + rows * SLOT_PITCH
      ctx.drawImage(assets.chest, 0, 0, GUI_W, topH, 0, 0, GUI_W * SCALE, topH * SCALE)
      ctx.drawImage(assets.chest, 0, 215, GUI_W, 7, 0, topH * SCALE, GUI_W * SCALE, 7 * SCALE)
    }

    // Konteyner basliklari Minecraft'ta golgesiz ve koyu gri cizilir.
    const titleSpans = parseMcText(model.title).map((s) => ({
      ...s,
      style: { ...s.style, color: s.style.color ?? TITLE_COLOR }
    }))
    assets.font.draw(ctx, titleSpans, 8, 6, SCALE, false)

    for (let slot = 0; slot < rows * 9; slot++) {
      const item = bySlot.get(slot)
      if (!item) continue
      const x = 8 + (slot % 9) * SLOT_PITCH
      const y = 18 + Math.floor(slot / 9) * SLOT_PITCH
      const tex = textureCache.get(itemId(item.material)) ?? null

      if (tex) {
        ctx.drawImage(tex, x * SCALE, y * SCALE, 16 * SCALE, 16 * SCALE)
      } else {
        ctx.fillStyle = '#f800f8'
        ctx.fillRect(x * SCALE, y * SCALE, 16 * SCALE, 16 * SCALE)
        ctx.fillStyle = '#000000'
        ctx.fillRect(x * SCALE, y * SCALE, 8 * SCALE, 8 * SCALE)
        ctx.fillRect((x + 8) * SCALE, (y + 8) * SCALE, 8 * SCALE, 8 * SCALE)
      }

      if (item.key === selectedKey) {
        ctx.strokeStyle = '#4ade80'
        ctx.lineWidth = 2
        ctx.strokeRect(x * SCALE - 1, y * SCALE - 1, 16 * SCALE + 2, 16 * SCALE + 2)
      }
    }

    if (hover) {
      const hx = 8 + (hover.slot % 9) * SLOT_PITCH
      const hy = 18 + Math.floor(hover.slot / 9) * SLOT_PITCH
      ctx.fillStyle = 'rgba(255,255,255,0.35)'
      ctx.fillRect(hx * SCALE, hy * SCALE, 16 * SCALE, 16 * SCALE)

      const item = bySlot.get(hover.slot)
      if (item) drawTooltip(ctx, assets, item, hover.gx, hover.gy)
    }

    ctx.restore()
  }, [assets, model, selectedKey, hover, rows, guiH, texturesReady])

  /** Minecraft tooltip'i: nine-slice arka plan + cerceve, isim ve lore. */
  function drawTooltip(
    ctx: CanvasRenderingContext2D,
    a: Assets,
    item: MenuItemModel,
    mouseX: number,
    mouseY: number
  ): void {
    // Tuvale sigmayan satirlar Minecraft'taki gibi sarilir.
    const maxLineW = 170
    const lines = [
      parseMcText(item.displayName ?? item.material),
      ...item.lore.map((l) => parseMcText(l))
    ].flatMap((l) => a.font.wrap(l, maxLineW))
    const textW = Math.max(...lines.map((l) => a.font.measure(l)))
    const gap = item.lore.length > 0 ? 2 : 0
    const textH = lines.length * 10 - 2 + gap

    const pad = 4
    const boxW = textW + pad * 2
    const boxH = textH + pad * 2

    // Minecraft'ta tooltip'in sol-ust kosesi imlecin biraz sag-altinda durur
    // ve GUI'nin uzerini kaplar. Sigmadiginda kosede ziplamak yerine sadece
    // sinira dayanacak kadar kaydiriyoruz; boylece imlecin yaninda kaliyor.
    const minX = -PAD_X + 2
    const maxX = GUI_W + PAD_X - 2
    const maxY = guiH + PAD_Y - 2

    let boxX = mouseX + 12
    let boxY = mouseY + 12
    if (boxX + boxW > maxX) boxX = maxX - boxW
    if (boxX < minX) boxX = minX
    if (boxY + boxH > maxY) boxY = maxY - boxH
    if (boxY < 2) boxY = 2

    tooltipFrame(ctx, boxX, boxY, boxW, boxH, SCALE)

    let ty = boxY + pad
    lines.forEach((spans, i) => {
      a.font.draw(ctx, spans, boxX + pad, ty, SCALE, true)
      ty += 10 + (i === 0 ? gap : 0)
    })
  }

  /** Fare olayini GUI pikseline ve varsa slot indeksine cevirir. */
  const pointFromEvent = (
    e: React.MouseEvent<HTMLCanvasElement>
  ): { gx: number; gy: number; slot: number | null } => {
    const rect = e.currentTarget.getBoundingClientRect()
    const gx = ((e.clientX - rect.left) / rect.width) * (GUI_W + PAD_X * 2) - PAD_X
    const gy = ((e.clientY - rect.top) / rect.height) * (guiH + PAD_Y)
    const col = Math.floor((gx - 7) / SLOT_PITCH)
    const row = Math.floor((gy - 17) / SLOT_PITCH)
    const inside = col >= 0 && col <= 8 && row >= 0 && row < rows
    return { gx, gy, slot: inside ? row * 9 + col : null }
  }

  if (assetError) {
    return (
      <div className="rounded bg-amber-900/40 p-3 text-xs text-amber-200">
        Minecraft assetleri yuklenemedi: {assetError}
        <div className="mt-1 text-amber-300/70">
          Onizleme icin bir Minecraft surumunun bir kez baslatilmis olmasi gerekiyor.
        </div>
      </div>
    )
  }

  if (!assets) {
    return <div className="p-3 text-xs text-neutral-500">Minecraft assetleri yukleniyor…</div>
  }

  return (
    <canvas
      ref={canvasRef}
      className="cursor-pointer"
      style={{
        imageRendering: 'pixelated',
        // Tuvalin dahili boyutuyla birebir: kucultme olursa piksel sanati bulaniklasir.
        width: (GUI_W + PAD_X * 2) * SCALE,
        height: (guiH + PAD_Y) * SCALE
      }}
      onMouseMove={(e) => {
        const { gx, gy, slot } = pointFromEvent(e)
        setHover(slot === null ? null : { slot, gx, gy })
      }}
      onMouseLeave={() => setHover(null)}
      onClick={(e) => {
        const { slot } = pointFromEvent(e)
        if (slot === null) return onSelect(null)
        const item = model.items.find((i) => i.slots.includes(slot))
        onSelect(item ? item.key : null)
      }}
    />
  )
}
