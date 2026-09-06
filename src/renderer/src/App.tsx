import { useCallback, useEffect, useState } from 'react'
import CodeMirror from '@uiw/react-codemirror'
import { yaml } from '@codemirror/lang-yaml'
import { oneDark } from '@codemirror/theme-one-dark'
import MenuPanel from './MenuPanel'

export default function App(): React.ReactElement {
  const [root, setRoot] = useState<string | null>(null)
  const [files, setFiles] = useState<string[]>([])
  const [openFile, setOpenFile] = useState<string | null>(null)
  const [text, setText] = useState('')
  const [savedText, setSavedText] = useState('')
  const [status, setStatus] = useState('')

  const dirty = openFile !== null && text !== savedText

  const openFolder = async (): Promise<void> => {
    const picked = await window.ourania.openFolder()
    if (!picked) return
    setRoot(picked)
    setOpenFile(null)
    setText('')
    setSavedText('')
    try {
      setFiles(await window.ourania.listYaml(picked))
      setStatus('')
    } catch (e) {
      setStatus(e instanceof Error ? e.message : String(e))
    }
  }

  const open = async (rel: string): Promise<void> => {
    if (!root) return
    try {
      const content = await window.ourania.readFile(root, rel)
      setOpenFile(rel)
      setText(content)
      setSavedText(content)
      setStatus('')
    } catch (e) {
      setStatus(e instanceof Error ? e.message : String(e))
    }
  }

  const save = useCallback(async (): Promise<void> => {
    if (!root || !openFile) return
    try {
      await window.ourania.writeFile(root, openFile, text)
      setSavedText(text)
      setStatus(`Kaydedildi: ${openFile}`)
    } catch (e) {
      setStatus(e instanceof Error ? e.message : String(e))
    }
  }, [root, openFile, text])

  // Ctrl/Cmd+S kaydeder; tarayicinin kendi kaydetme davranisini bastiriyoruz.
  useEffect(() => {
    const onKey = (e: KeyboardEvent): void => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
        e.preventDefault()
        void save()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [save])

  return (
    <div className="flex h-screen flex-col bg-neutral-900 text-neutral-100">
      <header className="flex items-center gap-3 border-b border-neutral-800 px-3 py-2 text-sm">
        <span className="font-semibold tracking-wide">Ourania</span>
        <button
          onClick={() => void openFolder()}
          className="rounded bg-neutral-800 px-2 py-1 hover:bg-neutral-700"
        >
          Klasor ac
        </button>
        <button
          onClick={() => void save()}
          disabled={!dirty}
          className="rounded bg-neutral-800 px-2 py-1 hover:bg-neutral-700 disabled:opacity-40"
        >
          Kaydet {dirty ? '•' : ''}
        </button>
        <span className="truncate text-neutral-500">
          {root ?? 'klasor secilmedi'}
          {openFile && ` › ${openFile}`}
        </span>
        <span className="ml-auto truncate text-neutral-500">{status}</span>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside className="w-72 shrink-0 overflow-y-auto border-r border-neutral-800">
          {files.length === 0 ? (
            <p className="p-3 text-sm text-neutral-600">
              {root ? 'YAML dosyasi yok.' : 'Baslamak icin bir klasor ac.'}
            </p>
          ) : (
            <ul className="py-1">
              {files.map((f) => (
                <li key={f}>
                  <button
                    onClick={() => void open(f)}
                    title={f}
                    className={[
                      'block w-full truncate px-3 py-1 text-left text-xs hover:bg-neutral-800',
                      f === openFile ? 'bg-neutral-800 text-emerald-300' : 'text-neutral-400'
                    ].join(' ')}
                  >
                    {f}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </aside>

        <main className="min-w-0 flex-1 overflow-hidden">
          {openFile ? (
            <CodeMirror
              value={text}
              height="100%"
              theme={oneDark}
              extensions={[yaml()]}
              onChange={setText}
              style={{ height: '100%', fontSize: 13 }}
            />
          ) : (
            <p className="p-4 text-sm text-neutral-600">Soldan bir dosya sec.</p>
          )}
        </main>

        <aside className="w-[640px] shrink-0 overflow-hidden border-l border-neutral-800">
          {openFile ? (
            <MenuPanel text={text} onChange={setText} />
          ) : (
            <p className="p-4 text-sm text-neutral-600">Menu paneli</p>
          )}
        </aside>
      </div>
    </div>
  )
}
