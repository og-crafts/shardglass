import { useEffect, useRef } from 'react'
import { EditorState, Prec, type Extension } from '@codemirror/state'
import { EditorView, keymap, lineNumbers, drawSelection, highlightActiveLine } from '@codemirror/view'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { json } from '@codemirror/lang-json'
import { autocompletion, closeBrackets, type CompletionContext } from '@codemirror/autocomplete'
import { search, searchKeymap } from '@codemirror/search'
import { bracketMatching, HighlightStyle, syntaxHighlighting } from '@codemirror/language'
import { tags as t } from '@lezer/highlight'

const colours = syntaxHighlighting(HighlightStyle.define([
  { tag: t.propertyName, color: 'var(--code-key)' }, { tag: t.string, color: 'var(--code-str)' }, { tag: [t.number, t.bool, t.null], color: 'var(--code-num)' }]))
export interface EditorProps { value: string; onChange?: (s: string) => void; onRun?: (pos: number) => void; words?: string[]; label: string; plain?: boolean; onCursor?: (pos: number) => void }
export function Editor(p: EditorProps) {
  const box = useRef<HTMLDivElement>(null), view = useRef<EditorView>(), latest = useRef(p)
  latest.current = p
  useEffect(() => {
    const complete = (c: CompletionContext) => {
      const w = c.matchBefore(/[\w./*@?-]+/)
      if (!w && !c.explicit) return null
      return { from: w?.from ?? c.pos, options: [...new Set(latest.current.words ?? [])].map((label) => ({ label })), validFor: /^[\w./*@?-]*$/ }
    }
    const ext: Extension[] = [
      Prec.highest(keymap.of([{ key: 'Mod-Enter', run: (v) => { latest.current.onRun?.(v.state.selection.main.head); return !!latest.current.onRun } }])),
      lineNumbers(), history(), drawSelection(), bracketMatching(), closeBrackets(), search(), highlightActiveLine(), ...(p.onChange ? [EditorView.lineWrapping] : []), colours,
      keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap, ...(p.onChange ? [indentWithTab] : [])]),
      EditorView.contentAttributes.of({ 'aria-label': p.label }), EditorState.readOnly.of(!p.onChange),
      EditorView.updateListener.of((u) => { if (u.docChanged) latest.current.onChange?.(u.state.doc.toString()); if (u.selectionSet) latest.current.onCursor?.(u.state.selection.main.head) }),
    ]
    if (!p.plain) ext.push(json())
    if (p.onChange) ext.push(autocompletion({ override: [complete] }))
    view.current = new EditorView({ parent: box.current!, state: EditorState.create({ doc: p.value, extensions: ext }) })
    return () => view.current?.destroy()
  }, [])
  useEffect(() => { const v = view.current; if (v && v.state.doc.toString() !== p.value) v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: p.value } }) }, [p.value])
  return <div className="editor" ref={box} />
}
