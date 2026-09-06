import type { YamlDoc, YamlPath } from '../yaml-doc/yaml-doc'
import { detectMenu } from '../menu-detect/menu-detect'

export interface MenuItemModel {
  key: string
  slots: number[]
  material: string
  displayName: string | null
  lore: string[]
  paths: {
    material: YamlPath
    displayName: YamlPath
    lore: YamlPath
    /** Belgede hangisi kullaniliyorsa onun yolu: `slot` veya `slots`. */
    slot: YamlPath
  }
}

export interface MenuModel {
  title: string
  size: number
  items: MenuItemModel[]
  paths: {
    title: YamlPath
    size: YamlPath
  }
}

function readSlots(doc: YamlDoc, key: string): { slots: number[]; path: YamlPath } {
  const single = doc.getIn(['items', key, 'slot'])
  if (typeof single === 'number') {
    return { slots: [single], path: ['items', key, 'slot'] }
  }

  // Koleksiyon oldugu icin getJs sart; getIn burada yaml dugumu dondururdu.
  const many = doc.getJs(['items', key, 'slots'])
  if (Array.isArray(many)) {
    return {
      slots: many.filter((s): s is number => typeof s === 'number'),
      path: ['items', key, 'slots']
    }
  }

  return { slots: [], path: ['items', key, 'slot'] }
}

function readLore(doc: YamlDoc, key: string): string[] {
  const lore = doc.getJs(['items', key, 'lore'])
  if (!Array.isArray(lore)) return []
  return lore.map((line) => (typeof line === 'string' ? line : String(line ?? '')))
}

/**
 * Belgeden normalize menu modeli cikarir. Belge DeluxeMenus menusu degilse null.
 *
 * Her alan kendi YAML yolunu tasir; duzenleme bu yol uzerinden geri yazilir.
 */
export function buildMenuModel(doc: YamlDoc): MenuModel | null {
  if (detectMenu(doc).kind !== 'menu') return null

  const rawSize = doc.getIn(['size'])
  const rawRows = doc.getIn(['rows'])
  const size =
    typeof rawSize === 'number'
      ? rawSize
      : typeof rawRows === 'number'
        ? rawRows * 9
        : 27

  const title = doc.getIn(['menu_title'])

  const items: MenuItemModel[] = []
  for (const key of doc.keysAt(['items'])) {
    const material = doc.getIn(['items', key, 'material'])
    if (typeof material !== 'string') continue

    const { slots, path: slotPath } = readSlots(doc, key)
    const displayName = doc.getIn(['items', key, 'display_name'])

    items.push({
      key,
      slots,
      material,
      displayName: typeof displayName === 'string' ? displayName : null,
      lore: readLore(doc, key),
      paths: {
        material: ['items', key, 'material'],
        displayName: ['items', key, 'display_name'],
        lore: ['items', key, 'lore'],
        slot: slotPath
      }
    })
  }

  return {
    title: typeof title === 'string' ? title : '',
    size,
    items,
    paths: {
      title: ['menu_title'],
      size:
        typeof rawSize === 'number'
          ? ['size']
          : typeof rawRows === 'number'
            ? ['rows']
            : ['size']
    }
  }
}

/**
 * Model bir anlik goruntu. `yaml`'in setIn'i eksik ara dugumleri hata yerine
 * yeniden yaratir; bu yuzden bayat bir yol uzerinden korumasiz yazma, kullanici
 * metin editorunde sildigi yapiyi sessizce config'ine geri dogurur. Sahibi
 * duran container'i (yaprak degil -- yaprak yaratmak mesru) dogrula, yoksa
 * throw et. deleteIn'in mevcut durusuyla ayni.
 */
function assertContainer(doc: YamlDoc, path: YamlPath): void {
  if (!doc.has(path)) {
    throw new Error(
      `Bayat yol: [${path.join(', ')}] belgede yok. Model eskimis, ` +
        `buildMenuModel ile yeniden kurulmali.`
    )
  }
}

const itemContainer = (item: MenuItemModel): YamlPath => ['items', item.key]

export function setTitle(doc: YamlDoc, model: MenuModel, value: string): void {
  assertContainer(doc, model.paths.title)
  doc.setIn(model.paths.title, value)
}

export function setItemMaterial(doc: YamlDoc, item: MenuItemModel, value: string): void {
  assertContainer(doc, itemContainer(item))
  doc.setIn(item.paths.material, value)
}

export function setItemDisplayName(
  doc: YamlDoc,
  item: MenuItemModel,
  value: string
): void {
  assertContainer(doc, itemContainer(item))
  doc.setIn(item.paths.displayName, value)
}

export function setItemLoreLine(
  doc: YamlDoc,
  item: MenuItemModel,
  index: number,
  value: string
): void {
  if (index < 0 || index >= item.lore.length) {
    throw new Error(
      `setItemLoreLine: gecersiz indeks ${index}, lore uzunlugu ${item.lore.length}`
    )
  }
  assertContainer(doc, itemContainer(item))
  doc.setIn([...item.paths.lore, index], value)
}
