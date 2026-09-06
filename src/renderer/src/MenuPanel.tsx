import { useState } from 'react'
import { YamlDoc } from '@core/yaml-doc/yaml-doc'
import { detectMenu } from '@core/menu-detect/menu-detect'
import {
  buildMenuModel,
  setItemMaterial,
  setItemDisplayName,
  setItemLoreLine,
  setTitle,
  type MenuItemModel
} from '@core/menu-model/menu-model'
import McText from './McText'

interface Props {
  text: string
  onChange: (next: string) => void
}

/**
 * Bir duzenlemeyi belgeye uygular.
 *
 * Her cagride belge ve model taze kuruluyor: model bir anlik goruntudur ve
 * metin editorunden gelen degisiklikten sonra elde tutulan model bayatlar.
 * Taze kurmak stale-path yazmasini bastan imkansiz kilar.
 */
function applyEdit(
  text: string,
  itemKey: string | null,
  mutate: (doc: YamlDoc, item: MenuItemModel | null) => void
): string | null {
  const doc = YamlDoc.parse(text)
  const model = buildMenuModel(doc)
  if (!model) return null

  const item = itemKey === null ? null : (model.items.find((i) => i.key === itemKey) ?? null)
  if (itemKey !== null && !item) return null

  mutate(doc, item)
  return doc.toString()
}

function shortMaterial(material: string): string {
  const bare = material.includes(':') ? material.slice(material.indexOf(':') + 1) : material
  return bare.replace(/_/g, ' ').toLowerCase()
}

export default function MenuPanel({ text, onChange }: Props): React.ReactElement {
  const [selected, setSelected] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  const doc = YamlDoc.parse(text)

  if (!doc.valid) {
    return (
      <div className="p-4 text-sm">
        <div className="inline-block rounded bg-amber-900/50 px-2 py-1 text-amber-200">
          YAML gecersiz
        </div>
        <ul className="mt-3 space-y-1 text-neutral-400">
          {doc.errors.slice(0, 5).map((e, i) => (
            <li key={i}>{e}</li>
          ))}
        </ul>
      </div>
    )
  }

  const detection = detectMenu(doc)

  if (detection.kind !== 'menu') {
    return (
      <div className="p-4 text-sm text-neutral-400">
        <div className="inline-block rounded bg-neutral-800 px-2 py-1 text-neutral-300">
          {detection.kind === 'index' ? 'DeluxeMenus indeksi' : 'Duz YAML'}
        </div>
        <p className="mt-3">
          Menu modu kapali. Skor {detection.score} / esik 7.
          {detection.signals.length > 0 && (
            <> Bulunan sinyaller: {detection.signals.join(', ')}.</>
          )}
        </p>
      </div>
    )
  }

  const model = buildMenuModel(doc)!
  const rows = Math.max(1, Math.ceil(model.size / 9))
  const bySlot = new Map<number, MenuItemModel>()
  for (const item of model.items) {
    for (const slot of item.slots) bySlot.set(slot, item)
  }

  const current = selected === null ? null : (model.items.find((i) => i.key === selected) ?? null)

  const edit = (
    itemKey: string | null,
    mutate: (doc: YamlDoc, item: MenuItemModel | null) => void
  ): void => {
    try {
      const next = applyEdit(text, itemKey, mutate)
      if (next === null) {
        setError('Duzenleme uygulanamadi: hedef bulunamadi.')
        return
      }
      setError(null)
      onChange(next)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <div className="flex h-full flex-col overflow-y-auto p-4 text-sm">
      <div className="mb-3 flex items-center gap-2">
        <span className="rounded bg-emerald-900/60 px-2 py-1 text-emerald-200">
          DeluxeMenus menusu
        </span>
        <span className="text-neutral-500">
          skor {detection.score} · {model.size} slot · {model.items.length} item
        </span>
      </div>

      <label className="mb-1 block text-xs uppercase tracking-wide text-neutral-500">
        Baslik
      </label>
      <div className="mb-2 rounded bg-neutral-950 px-2 py-1">
        <McText text={model.title} />
      </div>
      <input
        className="mb-4 w-full rounded border border-neutral-700 bg-neutral-800 px-2 py-1 font-mono text-xs"
        value={model.title}
        onChange={(e) => {
          const v = e.target.value
          edit(null, (d) => setTitle(d, buildMenuModel(d)!, v))
        }}
      />

      <label className="mb-1 block text-xs uppercase tracking-wide text-neutral-500">
        Slotlar
      </label>
      <div className="mb-4 inline-grid grid-cols-9 gap-1 rounded bg-neutral-950 p-2">
        {Array.from({ length: rows * 9 }, (_, slot) => {
          const item = bySlot.get(slot)
          const active = item?.key === selected
          return (
            <button
              key={slot}
              title={item ? `${slot} · ${item.material}` : String(slot)}
              onClick={() => setSelected(item ? item.key : null)}
              className={[
                'flex h-9 w-9 items-center justify-center rounded border text-[9px] leading-tight',
                item
                  ? 'border-neutral-600 bg-neutral-700 text-neutral-200 hover:border-emerald-500'
                  : 'border-neutral-800 bg-neutral-900 text-neutral-700',
                active ? 'ring-2 ring-emerald-500' : ''
              ].join(' ')}
            >
              {item ? shortMaterial(item.material).slice(0, 5) : slot}
            </button>
          )
        })}
      </div>

      {error && (
        <div className="mb-3 rounded bg-red-900/50 px-2 py-1 text-red-200">{error}</div>
      )}

      {current ? (
        <div className="space-y-3">
          <div className="text-xs uppercase tracking-wide text-neutral-500">
            Item: {current.key} · slot {current.slots.join(', ') || '-'}
          </div>

          <div>
            <label className="mb-1 block text-xs text-neutral-500">Material</label>
            <input
              className="w-full rounded border border-neutral-700 bg-neutral-800 px-2 py-1 font-mono text-xs"
              value={current.material}
              onChange={(e) => {
                const v = e.target.value
                edit(current.key, (d, item) => setItemMaterial(d, item!, v))
              }}
            />
          </div>

          <div>
            <label className="mb-1 block text-xs text-neutral-500">Display name</label>
            <div className="mb-1 rounded bg-neutral-950 px-2 py-1">
              <McText text={current.displayName ?? ''} />
            </div>
            <input
              className="w-full rounded border border-neutral-700 bg-neutral-800 px-2 py-1 font-mono text-xs"
              value={current.displayName ?? ''}
              onChange={(e) => {
                const v = e.target.value
                edit(current.key, (d, item) => setItemDisplayName(d, item!, v))
              }}
            />
          </div>

          <div>
            <label className="mb-1 block text-xs text-neutral-500">
              Lore ({current.lore.length} satir)
            </label>
            <div className="mb-2 rounded bg-neutral-950 px-2 py-1">
              {current.lore.map((line, i) => (
                <div key={i}>
                  <McText text={line} />
                </div>
              ))}
            </div>
            {current.lore.map((line, i) => (
              <input
                key={i}
                className="mb-1 w-full rounded border border-neutral-700 bg-neutral-800 px-2 py-1 font-mono text-xs"
                value={line}
                onChange={(e) => {
                  const v = e.target.value
                  edit(current.key, (d, item) => setItemLoreLine(d, item!, i, v))
                }}
              />
            ))}
            <p className="text-xs text-neutral-600">
              Satir ekleme/silme henuz yok — YAML tarafindan yap.
            </p>
          </div>
        </div>
      ) : (
        <p className="text-neutral-600">Duzenlemek icin bir slot sec.</p>
      )}
    </div>
  )
}
