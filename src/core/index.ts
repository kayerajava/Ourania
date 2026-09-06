export { YamlDoc, type YamlPath } from './yaml-doc/yaml-doc'
export { parseMcText, interpolateHex, type McSpan, type McStyle } from './mc-text/mc-text'
export { LEGACY_COLORS, NAMED_COLORS, LEGACY_FORMATS } from './mc-text/colors'
export {
  detectMenu,
  MENU_THRESHOLD,
  type DetectKind,
  type DetectResult
} from './menu-detect/menu-detect'
export {
  buildMenuModel,
  setTitle,
  setItemMaterial,
  setItemDisplayName,
  setItemLoreLine,
  type MenuModel,
  type MenuItemModel
} from './menu-model/menu-model'
