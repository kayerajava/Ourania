import { parseMcText, type McSpan } from '@core/mc-text/mc-text'

function spanStyle(span: McSpan): React.CSSProperties {
  const s = span.style
  const decorations = [
    s.underlined ? 'underline' : null,
    s.strikethrough ? 'line-through' : null
  ].filter(Boolean)

  return {
    color: s.color ?? '#ffffff',
    fontWeight: s.bold ? 700 : 400,
    fontStyle: s.italic ? 'italic' : 'normal',
    textDecoration: decorations.length > 0 ? decorations.join(' ') : undefined,
    // ponytail: obfuscated'i animasyonla degil sabit bulanikla gosteriyoruz.
    filter: s.obfuscated ? 'blur(2px)' : undefined
  }
}

/** Minecraft bicimlendirilmis bir metni renkli olarak cizer. */
export default function McText({ text }: { text: string }): React.ReactElement {
  const spans = parseMcText(text)
  if (spans.length === 0) return <span className="text-neutral-600">&nbsp;</span>

  return (
    <span className="font-mono whitespace-pre-wrap">
      {spans.map((span, i) => (
        <span key={i} style={spanStyle(span)}>
          {span.text}
        </span>
      ))}
    </span>
  )
}
