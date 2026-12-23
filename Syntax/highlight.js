import hljs from "highlight.js/lib/common"
import dockerfile from "highlight.js/lib/languages/dockerfile"
import cmake from "highlight.js/lib/languages/cmake"
import dart from "highlight.js/lib/languages/dart"

hljs.registerLanguage("dockerfile", dockerfile)
hljs.registerLanguage("cmake", cmake)
hljs.registerLanguage("dart", dart)

const aliases = new Map(Object.entries({
  h: "cpp", hh: "cpp", hxx: "cpp", mm: "objectivec", m: "objectivec",
  jsx: "javascript", mjs: "javascript", cjs: "javascript", tsx: "typescript",
  mts: "typescript", cts: "typescript", vue: "xml", svelte: "xml", plist: "xml",
  svg: "xml", jsonc: "json", jsonl: "json", toml: "ini", pyi: "python",
  zsh: "bash", zshrc: "bash", bashrc: "bash", sh: "bash", kt: "kotlin",
  patch: "diff", "cmakelists.txt": "cmake"
}))

const colors = {
  comment: 0x8e99a8, quote: 0x8e99a8, meta: 0xd9a4ff, keyword: 0xc79af4,
  string: 0xa2d48b, regexp: 0x7ddbcf, addition: 0xa2d48b, link: 0x7ddbcf,
  number: 0xf4b77f, literal: 0xf4b77f, symbol: 0xf4b77f, bullet: 0xf4b77f,
  title: 0x79baff, section: 0x79baff, "title.class": 0xf2cc88, type: 0xf2cc88,
  built_in: 0x70d0d9, variable: 0xf29aa4, name: 0xf08088, deletion: 0xf08088,
  attr: 0x86c7ff, attribute: 0xf2cc88, property: 0x9fd8ff, selector: 0xf29aa4,
  operator: 0x7ddbcf, subst: null
}

// Both JavaScript strings and NSTextView ranges use UTF-16 offsets. Walk the
// pinned highlight.js token tree directly to preserve whitespace and escapes.
globalThis.rainHighlight = (source, filename, extension) => {
  const key = aliases.has(filename) ? filename : (extension || filename)
  const language = aliases.get(key) || key
  if (!hljs.getLanguage(language) || ["txt", "text", "plaintext"].includes(language)) return []
  const result = hljs.highlight(source, { language, ignoreIllegals: true })
  const spans = []
  const stack = []
  let offset = 0
  result._emitter.walk({
    openNode({scope = ""}) {
      const base = scope.split(/[.-]/)[0]
      const color = Object.hasOwn(colors, scope) ? colors[scope] : colors[base]
      stack.push(color === undefined ? stack.at(-1) : color)
    },
    closeNode() { stack.pop() },
    addText(text) {
      const color = stack.at(-1)
      if (color && text.length) spans.push(offset, text.length, color)
      offset += text.length
    }
  })
  return offset === source.length ? spans : []
}
