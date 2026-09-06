import type { YamlDoc } from '../yaml-doc/yaml-doc'

export type DetectKind = 'menu' | 'index' | 'plain'

export interface DetectResult {
  kind: DetectKind
  score: number
  signals: string[]
}

/** Bu puani ve ustunu alan belge DeluxeMenus menusu sayilir. */
export const MENU_THRESHOLD = 7

const OPTIONAL_KEYS = [
  'open_command',
  'register_command',
  'update_interval',
  'menu_type'
] as const

/**
 * Bir YAML belgesinin DeluxeMenus menusu olup olmadigini skorlar.
 *
 * `gui_menus` anahtari varsa belge DeluxeMenus'un ana `config.yml` indeksidir;
 * menu degil, menu listesidir.
 */
export function detectMenu(doc: YamlDoc): DetectResult {
  if (!doc.valid) return { kind: 'plain', score: 0, signals: [] }

  if (doc.has(['gui_menus'])) {
    return { kind: 'index', score: 0, signals: ['gui_menus'] }
  }

  const signals: string[] = []
  let score = 0

  if (typeof doc.getIn(['menu_title']) === 'string') {
    score += 3
    signals.push('menu_title')
  }

  const itemKeys = doc.keysAt(['items'])
  const withMaterial = itemKeys.filter(
    (k) => typeof doc.getIn(['items', k, 'material']) === 'string'
  )

  if (withMaterial.length > 0) {
    score += 3
    signals.push('items.material')

    const hasSlot = withMaterial.some(
      (k) => doc.has(['items', k, 'slot']) || doc.has(['items', k, 'slots'])
    )
    if (hasSlot) {
      score += 2
      signals.push('items.slot')
    }
  }

  const size = doc.getIn(['size'])
  const rows = doc.getIn(['rows'])
  const sizeOk = typeof size === 'number' && size > 0 && size <= 54 && size % 9 === 0
  const rowsOk = typeof rows === 'number' && rows >= 1 && rows <= 6

  if (sizeOk || rowsOk) {
    score += 2
    signals.push('size')
  }

  let optional = 0
  for (const key of OPTIONAL_KEYS) {
    if (optional >= 2) break
    if (doc.has([key])) {
      score += 1
      optional += 1
      signals.push(key)
    }
  }

  return {
    kind: score >= MENU_THRESHOLD ? 'menu' : 'plain',
    score,
    signals
  }
}
