import { Schema } from 'prosemirror-model'
import {
  schema as base,
  MarkdownParser,
  MarkdownSerializer,
  defaultMarkdownParser,
  defaultMarkdownSerializer as standard
} from 'prosemirror-markdown'
import { EditorState } from 'prosemirror-state'
import { EditorView } from 'prosemirror-view'
import { baseKeymap, toggleMark, chainCommands, exitCode } from 'prosemirror-commands'
import { splitListItem, liftListItem, sinkListItem } from 'prosemirror-schema-list'
import { keymap } from 'prosemirror-keymap'
import { history, undo, redo } from 'prosemirror-history'
import { inputRules, wrappingInputRule, textblockTypeInputRule, undoInputRule } from 'prosemirror-inputrules'
import MarkdownIt from 'markdown-it'

function cell(tag) {
  return {
    content: 'inline*',
    isolating: true,
    attrs: { align: { default: '' } },
    toDOM: node => [tag, { style: node.attrs.align }, 0],
    parseDOM: [{ tag }]
  }
}

const nodes = base.spec.nodes.append({
  table: {
    group: 'block',
    content: 'row+',
    isolating: true,
    toDOM: () => ['table', ['tbody', 0]],
    parseDOM: [{ tag: 'table' }]
  },
  row: { content: '(headcell|cell)+', toDOM: () => ['tr', 0], parseDOM: [{ tag: 'tr' }] },
  headcell: cell('th'),
  cell: cell('td'),
  check: {
    inline: true,
    group: 'inline',
    atom: true,
    attrs: { done: { default: false } },
    toDOM: node => ['input', { type: 'checkbox', checked: node.attrs.done ? 'checked' : null, contenteditable: 'false' }]
  }
})

const schema = new Schema({
  nodes,
  marks: base.spec.marks.addToEnd('strike', { toDOM: () => ['s', 0], parseDOM: [{ tag: 's' }] })
})

const md = MarkdownIt('commonmark', { html: false }).enable(['table', 'strikethrough'])
md.core.ruler.after('inline', 'rain', state => {
  state.env.blocks = state.tokens.filter(t => t.level === 0 && t.map && t.nesting !== -1).map(t => t.map)
  state.tokens.forEach((token, i) => {
    if (token.type !== 'inline' || state.tokens[i - 2]?.type !== 'list_item_open') return
    const text = token.children[0]
    const match = text?.type === 'text' && text.content.match(/^\[([xX ])\] /)
    if (match) {
      text.content = text.content.slice(4)
      const box = new state.Token('check', 'input', 0)
      box.done = match[1] !== ' '
      token.children.unshift(box)
    }
  })
})

const alignment = token => ({ align: token.attrGet('style') || '' })
const parser = new MarkdownParser(schema, md, {
  ...defaultMarkdownParser.tokens,
  s: { mark: 'strike' },
  table: { block: 'table' },
  thead: { ignore: true },
  tbody: { ignore: true },
  tr: { block: 'row' },
  th: { block: 'headcell', getAttrs: alignment },
  td: { block: 'cell', getAttrs: alignment },
  check: { node: 'check', getAttrs: token => ({ done: token.done }) }
})

const serializer = new MarkdownSerializer(
  {
    ...standard.nodes,
    bullet_list: (s, n) => s.renderList(n, '  ', () => '- '),
    check: (s, n) => s.write(n.attrs.done ? '[x] ' : '[ ] '),
    table(s, table) {
      table.forEach((row, _, index) => {
        const cells = []
        const aligns = []
        row.forEach(c => {
          const paragraph = schema.nodes.paragraph.create(null, c.content)
          const value = serializer.serialize(schema.nodes.doc.create(null, paragraph))
          cells.push(value.replace(/(?<!\\)\|/g, '\\|').replace(/\n/g, '<br>'))
          aligns.push(({ left: ':---', center: ':---:', right: '---:' })[c.attrs.align.split(':')[1]] || '---')
        })
        s.write(`| ${cells.join(' | ')} |\n`)
        if (index === 0) s.write(`| ${aligns.join(' | ')} |\n`)
      })
      s.closeBlock(table)
    }
  },
  {
    ...standard.marks,
    strike: { open: '~~', close: '~~', mixable: true, expelEnclosingWhitespace: true }
  }
)

// Keep unchanged source slices, including unusual spacing, reference definitions, and CRLF.
function createWriter(source, doc, ranges = []) {
  const newline = source.includes('\r\n') ? '\r\n' : '\n'
  const lines = [0]
  for (const match of source.matchAll(/\r\n|\r|\n/g)) {
    lines.push(match.index + match[0].length)
  }

  const original = []
  const lookup = new WeakMap()
  const serialized = new WeakMap()
  let end = 0

  if (ranges.length === doc.childCount) {
    doc.forEach((node, _, i) => {
      const [from, to] = ranges[i]
      const start = lines[from] ?? source.length
      const body = source.slice(start, lines[to] ?? source.length).replace(/[\r\n]+$/, '')
      const entry = { node, raw: body, prefix: source.slice(end, start), i }
      original.push(entry)
      lookup.set(node, entry)
      end = start + body.length
    })
  }
  const trailing = source.slice(end)

  function encode(node) {
    if (!serialized.has(node)) {
      const text = serializer
        .serialize(schema.nodes.doc.create(null, node))
        .replace(/\n+$/, '')
        .replace(/\n/g, newline)
      serialized.set(node, text)
    }
    return serialized.get(node)
  }

  return next => {
    if (next.eq(doc)) return source
    const parts = []
    const used = new Set()
    next.forEach((node, _, i) => {
      const same = original[i]
      const exact = lookup.get(node) || (same?.node.eq(node) ? same : null)
      const match = exact || (next.childCount === doc.childCount ? same : null)
      let gap = i === 0 ? '' : newline + newline
      if (match && !used.has(match.i)) {
        used.add(match.i)
        if (i === match.i && next.childCount === doc.childCount) gap = match.prefix
        else if (match.prefix.trim()) gap += match.prefix
      }
      parts.push(gap, exact ? exact.raw : encode(node))
    })
    for (const entry of original) {
      if (!used.has(entry.i) && entry.prefix.trim()) {
        parts.push(newline + newline, entry.prefix)
      }
    }
    return parts.join('') + trailing
  }
}

function decodeSource(encoded) {
  if (Uint8Array.fromBase64) return Uint8Array.fromBase64(encoded)
  const raw = atob(encoded)
  const bytes = new Uint8Array(raw.length)
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i)
  return bytes
}

function start() {
  const input = document.querySelector('#rain-source')
  const version = Number(input.dataset.version)
  const bytes = decodeSource(input.textContent)
  const source = new TextDecoder('utf-8', { ignoreBOM: true }).decode(bytes)
  input.remove()

  const env = {}
  const doc = parser.parse(source, env)
  const write = createWriter(source, doc, env.blocks)
  const { heading, blockquote, bullet_list, ordered_list, list_item, code_block, hard_break } = schema.nodes

  const commands = {
    undo,
    redo,
    strong: toggleMark(schema.marks.strong),
    em: toggleMark(schema.marks.em),
    code: toggleMark(schema.marks.code)
  }

  const bindings = {
    'Mod-z': undo,
    'Shift-Mod-z': redo,
    'Mod-b': commands.strong,
    'Mod-i': commands.em,
    Backspace: undoInputRule,
    Enter: splitListItem(list_item),
    Tab: sinkListItem(list_item),
    'Shift-Tab': liftListItem(list_item),
    'Shift-Enter': chainCommands(exitCode, (state, dispatch) => {
      if (dispatch) dispatch(state.tr.replaceSelectionWith(hard_break.create()).scrollIntoView())
      return true
    })
  }

  const rules = inputRules({
    rules: [
      textblockTypeInputRule(/^(#{1,6})\s$/, heading, m => ({ level: m[1].length })),
      textblockTypeInputRule(/^~~~\s$/, code_block),
      wrappingInputRule(/^\s*>\s$/, blockquote),
      wrappingInputRule(/^\s*([-+*])\s$/, bullet_list, { tight: true }),
      wrappingInputRule(/^(\d+)\.\s$/, ordered_list, m => ({ order: +m[1], tight: true }))
    ]
  })

  const send = text => window.webkit.messageHandlers.rainChange.postMessage({ version, text })
  const view = new EditorView(document.body, {
    state: EditorState.create({ schema, doc, plugins: [rules, history(), keymap(bindings), keymap(baseKeymap)] }),
    attributes: { 'aria-label': 'Markdown 可编辑预览', spellcheck: 'false', autocorrect: 'off', autocapitalize: 'off' },
    handleClickOn(view, pos, node, nodePos, event) {
      if (node.type !== schema.nodes.check) return false
      event.preventDefault()
      view.dispatch(view.state.tr.setNodeMarkup(nodePos, null, { done: !node.attrs.done }))
      return true
    },
    dispatchTransaction(tr) {
      const state = this.state.apply(tr)
      this.updateState(state)
      if (tr.docChanged) send(write(state.doc))
    }
  })

  for (const event of ['compositionstart', 'compositionend', 'blur']) {
    view.dom.addEventListener(event, () =>
      window.webkit.messageHandlers.rainChange.postMessage({ version, composing: event === 'compositionstart' })
    )
  }

  window.rainCommand = name => {
    view.focus()
    commands[name]?.(view.state, view.dispatch, view)
  }
}

try {
  start()
} catch (e) {
  window.webkit.messageHandlers.rainChange.postMessage({ error: String(e) })
}
