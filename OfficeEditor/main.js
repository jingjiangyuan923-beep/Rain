import { unzipSync, zipSync, strFromU8, strToU8 } from 'fflate'

const MAX_UNZIPPED_BYTES = 180 * 1024 * 1024
const MAX_ENTRY_BYTES = 96 * 1024 * 1024
const MAX_ENTRIES = 18000
const PRECOMPRESSED = /\.(png|jpe?g|gif|webp|avif|mp[34]|m4[av]|mov|pdf|woff2?|zip)$/i

// Canonical ECMA-376 CT_RPr element order so Word never reports unreadable XML.
const RPR_ORDER = [
  'rStyle', 'rFonts', 'b', 'bCs', 'i', 'iCs', 'caps', 'smallCaps',
  'strike', 'dstrike', 'outline', 'shadow', 'emboss', 'imprint',
  'noProof', 'snapToGrid', 'vanish', 'webHidden', 'color', 'spacing',
  'w', 'kern', 'position', 'sz', 'szCs', 'highlight', 'u', 'effect',
  'bdr', 'shd', 'fitText', 'vertAlign', 'rtl', 'cs', 'em', 'lang',
  'eastAsianLayout', 'specVanish', 'oMath', 'rPrChange'
]

const ALLOWED_COMMANDS = new Set(['bold', 'italic', 'underline', 'undo', 'redo'])

const send = event => window.webkit.messageHandlers.rainOffice.postMessage(event)

const create = (tag, parent, text) => {
  const el = document.createElement(tag)
  if (text !== undefined) el.textContent = text
  parent.append(el)
  return el
}

const child = (node, name) => Array.from(node?.children || []).find(c => c.localName === name)
const attr = (node, key) => Array.from(node?.attributes || []).find(a => a.localName === key)?.value

function parseXML(bytes) {
  const doc = new DOMParser().parseFromString(strFromU8(bytes), 'application/xml')
  if (doc.doctype || doc.querySelector('parsererror')) throw Error('无法解析文件的 XML。')
  return doc
}

function resolvePartPath(baseDir, target) {
  const raw = target.startsWith('/') ? target.slice(1) : `${baseDir}/${target}`
  const segments = []
  for (const part of raw.split('/')) {
    if (!part || part === '.') continue
    if (part === '..') segments.pop()
    else segments.push(part)
  }
  return segments.join('/')
}

function insertRPrChild(props, node) {
  const rank = RPR_ORDER.indexOf(node.localName)
  if (rank >= 0) {
    for (const sibling of Array.from(props.children)) {
      const siblingRank = RPR_ORDER.indexOf(sibling.localName)
      if (siblingRank > rank) {
        props.insertBefore(node, sibling)
        return
      }
    }
  }
  props.append(node)
}

function toBase64(bytes) {
  if (typeof bytes.toBase64 === 'function') return bytes.toBase64()
  const chunks = []
  for (let start = 0; start < bytes.length; start += 24576) {
    chunks.push(btoa(String.fromCharCode(...bytes.subarray(start, start + 24576))))
  }
  return chunks.join('')
}

function start() {
  const source = document.getElementById('data')
  const isWord = source.dataset.format === 'docx'
  const packed = Uint8Array.from(atob(source.textContent), c => c.charCodeAt(0))
  source.remove()

  let total = 0
  const keys = new Set()
  const files = unzipSync(packed, {
    filter: file => {
      total += file.originalSize
      if (total > MAX_UNZIPPED_BYTES || file.originalSize > MAX_ENTRY_BYTES || keys.size > MAX_ENTRIES) {
        throw Error('解压后的文档过大，已保留原文件。')
      }
      if (
        keys.has(file.name) ||
        file.name === '__proto__' ||
        file.name.includes('../') ||
        file.name.startsWith('/') ||
        file.name.startsWith('_xmlsignatures/')
      ) {
        throw Error('此文件包含签名或特殊结构，仅支持预览。')
      }
      keys.add(file.name)
      return true
    }
  })
  if (!files['[Content_Types].xml']) throw Error('不是可编辑的 Office 文档。')

  // Avoid recompressing already-compressed images/media on every autosave.
  const zipEntries = {}
  for (const [name, data] of Object.entries(files)) {
    zipEntries[name] = PRECOMPRESSED.test(name) ? [data, { level: 0 }] : [data, { level: 1 }]
  }

  const style = create('style', document.head)
  style.textContent = [
    '*{box-sizing:border-box}body{margin:0;background:#24272c;color:#d9dce1;font:13px -apple-system,system-ui}',
    'header{position:sticky;top:0;z-index:2;background:#1b1d21;display:flex;align-items:center;gap:4px;padding:4px 14px;border-bottom:1px solid #34373c}',
    'button,select{background:transparent;border:none;border-radius:5px;padding:4px 9px;color:#dbe0e8;min-width:28px;font-size:13px;cursor:pointer}',
    'button:hover,select:hover{background:#353a41}select{background:#30343a;color-scheme:dark;margin-left:5px}small{margin-left:auto;color:#9da4ae;font-size:11px}',
    'section{max-width:790px;margin:15px auto 22px;background:white;color:#1d2530;padding:4% 6%;font:12pt/1.65 -apple-system,system-ui;box-shadow:0 3px 14px #0002;min-height:160px}',
    'main{padding:0 17px}aside{font:600 12px -apple-system;margin-bottom:18px;color:#64748b}',
    '.line{white-space:pre-wrap;overflow-wrap:anywhere;min-height:1.6em;margin:3px -5px 7px;padding:1px 5px;outline:0;border-radius:3px;caret-color:#2563eb}',
    '.line:focus{box-shadow:0 0 0 1.5px #60a5fa;background:#f4f8ff}.line:hover:not(:focus){background:#f4f6f8}',
    '.heading{font-size:18pt;font-weight:600;color:#153654;margin-bottom:12px}.line[data-cell]{border-left:2px solid #d2dce5;padding-left:12px}',
    '.line:empty:before{content:"输入文字";color:#aab2bc;position:absolute;pointer-events:none;font-size:12px}',
    'article{padding:24px;line-height:1.8}'
  ].join('')

  const header = create('header', document.body)
  const main = create('main', document.body)
  let version = 0
  let timer = null
  let composing = false
  let active = null

  const pending = new Map()
  const touched = new Set()
  const records = new Map()

  function changed(el) {
    if (!records.has(el)) return
    pending.set(el, records.get(el))
    version++
    send({ version })
    clearTimeout(timer)
    if (!composing) timer = setTimeout(() => flush(false), 940)
  }

  function apply(command, value = null) {
    const el = document.getSelection()?.anchorNode?.parentElement?.closest('.line') || active
    if (!el) return
    if (document.activeElement !== el) el.focus()
    document.execCommand(command, false, value)
    changed(el)
  }

  for (const [label, cmd, hint] of [['B', 'bold', '加粗'], ['I', 'italic', '斜体'], ['U', 'underline', '下划线']]) {
    const button = create('button', header, label)
    button.title = hint
    if (label === 'B') button.style.fontWeight = '700'
    if (label === 'I') button.style.fontStyle = 'italic'
    if (label === 'U') button.style.textDecoration = 'underline'
    button.onmousedown = e => e.preventDefault()
    button.onclick = () => apply(cmd)
  }

  const sizeSelect = create('select', header)
  create('option', sizeSelect, '字号').value = ''
  for (const pt of [9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 40, 48, 56, 72]) {
    create('option', sizeSelect, `${pt} pt`).value = String(pt)
  }

  let savedRange = null
  sizeSelect.onmousedown = () => {
    const sel = getSelection()
    savedRange = sel.rangeCount ? sel.getRangeAt(0).cloneRange() : null
  }
  sizeSelect.onchange = () => {
    if (active && savedRange && sizeSelect.value && !savedRange.collapsed) {
      active.focus()
      const sel = getSelection()
      sel.removeAllRanges()
      sel.addRange(savedRange)
      document.execCommand('fontSize', false, '7')
      for (const font of active.querySelectorAll('font[size="7"]')) {
        font.removeAttribute('size')
        font.style.fontSize = `${sizeSelect.value}pt`
        for (const el of font.querySelectorAll('[style]')) el.style.removeProperty('font-size')
      }
      changed(active)
    }
    sizeSelect.selectedIndex = 0
  }

  for (const [icon, cmd, hint] of [['↶', 'undo', '撤销'], ['↷', 'redo', '重做']]) {
    const button = create('button', header, icon)
    button.title = hint
    button.onmousedown = e => e.preventDefault()
    button.onclick = () => apply(cmd)
  }
  create('small', header, isWord ? '正文与表格文字' : '按幻灯片编辑文字')

  const docs = new Map()
  const readPart = path => {
    if (!docs.has(path)) docs.set(path, parseXML(files[path]))
    return docs.get(path)
  }

  let pages = ['word/document.xml']
  if (!isWord) {
    const order = readPart('ppt/presentation.xml')
    const rels = readPart('ppt/_rels/presentation.xml.rels')
    const targets = new Map(
      Array.from(rels.documentElement.children, node => [node.getAttribute('Id'), node.getAttribute('Target')])
    )
    pages = Array.from(order.getElementsByTagNameNS('*', 'sldId'), node => {
      const id = Array.from(node.attributes).find(a => a.prefix && a.localName === 'id')?.value
      const target = targets.get(id) || ''
      return resolvePartPath('ppt', target)
    }).filter(path => Boolean(files[path]))
  }

  const isBasicRun = run =>
    run.localName === 'r' &&
    Array.from(run.children).every(c => c.localName === 't' || c.localName === 'rPr') &&
    Boolean(child(run, 't'))

  const expectedNS = isWord
    ? ['wordprocessingml/2006/main', '/wordprocessingml/main']
    : ['drawingml/2006/main', '/drawingml/main']

  for (const [pageIndex, path] of pages.entries()) {
    const xml = readPart(path)
    const section = create('section', main)
    if (!isWord) create('aside', section, `第 ${pageIndex + 1} 页  /  ${pages.length}`)

    const before = records.size
    const paragraphs = Array.from(xml.getElementsByTagNameNS('*', 'p'))
    for (const p of paragraphs) {
      const ns = p.namespaceURI
      if (!expectedNS.some(suffix => ns.endsWith(suffix))) continue
      if (p.getElementsByTagNameNS(ns, 'fldChar').length || p.getElementsByTagNameNS(ns, 'instrText').length) continue

      const pStyle = attr(child(child(p, 'pPr'), 'pStyle'), 'val') || ''
      let group = []

      function finishGroup() {
        if (!group.length) return
        const el = create('div', section)
        el.className = 'line'
        if (/heading|title|标题/i.test(pStyle) || (!isWord && records.size === before)) {
          el.classList.add('heading')
        }
        if (p.parentElement?.localName === 'tc') el.dataset.cell = '1'
        el.contentEditable = 'true'
        el.spellcheck = false
        el.setAttribute('role', 'textbox')
        el.setAttribute('aria-label', '编辑文字')

        const originals = group.map(r => r.cloneNode(true))
        for (const [i, r] of originals.entries()) {
          const prop = child(r, 'rPr')
          const text = Array.from(r.children).filter(c => c.localName === 't').map(c => c.textContent).join('')
          const span = create('span', el, text)
          span.dataset.index = String(i)

          const readVal = key => (isWord ? (child(prop, key) ? attr(child(prop, key), 'val') || '1' : null) : attr(prop, key))
          const isEnabled = v => Boolean(v) && !['0', 'false', 'off', 'none'].includes(v)
          if (readVal('b')) span.style.fontWeight = isEnabled(readVal('b')) ? 'bold' : 'normal'
          if (isEnabled(readVal('i'))) span.style.fontStyle = 'italic'
          if (isEnabled(readVal('u'))) span.style.textDecoration = 'underline'
          const pt = Number(readVal('sz')) / (isWord ? 2 : 100)
          if (pt > 0 && pt < 400) span.style.fontSize = `${pt}pt`
        }

        records.set(el, { originals, nodes: group, path, p, ns })
        el.onfocus = () => { active = el }
        el.oninput = () => changed(el)
        el.oncompositionstart = () => { composing = true; clearTimeout(timer) }
        el.oncompositionend = () => { composing = false; changed(el) }
        el.onpaste = event => {
          event.preventDefault()
          document.execCommand('insertText', false, event.clipboardData.getData('text/plain'))
        }
        el.ondrop = e => e.preventDefault()
        el.onkeydown = e => {
          if (e.isComposing) return
          if (e.key === 'Enter') {
            e.preventDefault()
            document.execCommand('insertLineBreak')
          }
        }
        group = []
      }

      for (const node of Array.from(p.children)) {
        if (isBasicRun(node)) group.push(node)
        else finishGroup()
      }
      if (isWord && !group.length && Array.from(p.children).every(c => c.localName === 'pPr')) {
        const r = xml.createElementNS(ns, 'w:r')
        r.append(xml.createElementNS(ns, 'w:t'))
        p.append(r)
        group.push(r)
      }
      finishGroup()
    }

    if (records.size === before) {
      create('aside', section, '此页没有可编辑的普通文字。请切回预览查看图形和图片。')
    }
  }

  function updateParagraph(el, rec) {
    const { originals, nodes, ns, p, path } = rec
    const xml = p.ownerDocument
    const prefix = p.prefix || (isWord ? 'w' : 'a')
    const make = name => xml.createElementNS(ns, `${prefix}:${name}`)
    const fresh = []

    function appendRun(text, element) {
      const index = Number(element.closest('[data-index]')?.dataset.index || 0)
      const template = originals[index] || originals[0]
      const run = template.cloneNode(false)
      const props = child(template, 'rPr')?.cloneNode(true) || make('rPr')

      // Keep inherited styles from Word paragraph styles and PowerPoint masters.
      const heading = el.classList.contains('heading')
      const property = name => (isWord ? (child(props, name) ? attr(child(props, name), 'val') || '1' : null) : attr(props, name))
      const enabled = (v, fallback = false) => (v == null ? fallback : !['0', 'false', 'off', 'none'].includes(v))
      const origBold = enabled(property('b'), heading)
      const origItalic = enabled(property('i'))
      const origUnderline = enabled(property('u'))
      const origSize = Number(property('sz')) / (isWord ? 2 : 100) || (heading ? 18 : 12)
      const css = getComputedStyle(element)

      function setProp(key, value) {
        if (!isWord) {
          props.setAttribute(key, value)
          return
        }
        const existing = child(props, key)
        const node = existing || make(key)
        node.setAttributeNS(ns, `${prefix}:val`, value)
        if (!existing) insertRPrChild(props, node)
      }

      if ((Number(css.fontWeight) >= 600) !== origBold) setProp('b', origBold ? '0' : '1')
      if ((css.fontStyle === 'italic') !== origItalic) setProp('i', origItalic ? '0' : '1')

      let underlined = false
      for (let node = element; node && node !== el.parentNode; node = node.parentElement) {
        if (getComputedStyle(node).textDecorationLine.includes('underline')) {
          underlined = true
          break
        }
      }
      if (underlined !== origUnderline) setProp('u', underlined ? (isWord ? 'single' : 'sng') : 'none')

      const size = parseFloat(css.fontSize) * 0.75
      if (size > 0 && size <= 400 && Math.abs(size - origSize) > 0.05) {
        setProp('sz', String(Math.round(size * (isWord ? 2 : 100))))
        if (isWord && child(props, 'szCs')) setProp('szCs', String(Math.round(size * 2)))
      }

      const t = make('t')
      if (isWord) t.setAttributeNS('http://www.w3.org/XML/1998/namespace', 'xml:space', 'preserve')
      t.textContent = text
      if (props.hasChildNodes() || props.attributes.length) run.append(props)
      run.append(t)
      fresh.push(run)
    }

    function appendBreak() {
      const br = make('br')
      if (isWord) {
        const r = make('r')
        r.append(br)
        fresh.push(r)
      } else {
        fresh.push(br)
      }
    }

    function walk(node) {
      if (node.nodeType === 3) {
        node.textContent.split('\n').forEach((segment, index) => {
          if (index) appendBreak()
          if (segment) appendRun(segment, node.parentElement)
        })
      } else if (node.nodeName === 'BR') {
        if (node.nextSibling) appendBreak()
      } else if (node.nodeType === 1) {
        if (node !== el && (node.nodeName === 'DIV' || node.nodeName === 'P') && node.previousSibling) {
          appendBreak()
        }
        for (const c of node.childNodes) walk(c)
      }
    }

    walk(el)
    if (!fresh.length) appendRun('', el)
    for (const node of fresh) p.insertBefore(node, nodes[0])
    for (const node of nodes) node.remove()
    rec.nodes = fresh
    touched.add(path)
  }

  function flush(force = false) {
    if (composing && !force) return
    clearTimeout(timer)
    if (!pending.size) {
      if (force) send({ synced: version })
      return
    }
    try {
      for (const [el, rec] of pending) updateParagraph(el, rec)
      for (const path of touched) {
        const bytes = strToU8(new XMLSerializer().serializeToString(docs.get(path)))
        parseXML(bytes)
        files[path] = bytes
        zipEntries[path] = [bytes, { level: 1 }]
      }
      touched.clear()
      const archive = zipSync(zipEntries)
      send({ version, data: toBase64(archive) })
      pending.clear()
    } catch (e) {
      send({ error: '无法写回文档，已保留原件。' })
    }
  }

  window.flushRain = flush
  window.rainCommand = name => {
    if (ALLOWED_COMMANDS.has(name)) apply(name)
  }
  send({ ready: true })
}

try {
  start()
} catch (e) {
  const message = '无法编辑此文件，请切换到预览。'
  document.body.replaceChildren()
  create('article', document.body, message)
  send({ error: message })
}
