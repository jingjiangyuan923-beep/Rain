// Executed in JavaScriptCore, outside the preview page. Only emit static HTML.
(() => {
    const md = markdownit({html: false, linkify: true})
    const escape = md.utils.escapeHtml
    const validate = md.validateLink
    md.validateLink = href => /^file:\/\/\//i.test(href) || validate(href)
    const web = /^https?:\/\//i
    const pathTarget = href => href.replace(/^file:\/\/\//i, "line-file://local/")
    const pathHint = "点击打开，按住 Option 点击复制路径"
    const anchor = (href, label) =>
        '<a href="' + escape(pathTarget(href)) + '" title="' +
        (web.test(href) ? '在浏览器中打开' : pathHint) + '">' + label + '</a>'

    const rules = md.renderer.rules
    const image = rules.image
    rules.link_open = (tokens, i, options, env, renderer) => {
        env.inLink = true
        const token = tokens[i]
        const href = pathTarget(token.attrGet("href"))
        token.attrSet("href", href)
        if (!token.attrGet("title")) token.attrSet("title", web.test(href) ? "在浏览器中打开" : pathHint)
        return renderer.renderToken(tokens, i, options)
    }
    rules.link_close = (tokens, i, options, env, renderer) => {
        env.inLink = false
        return renderer.renderToken(tokens, i, options)
    }
    rules.image = (tokens, i, options, env, renderer) => {
        const token = tokens[i]
        const src = pathTarget(token.attrGet("src"))
        token.attrSet("src", src)
        const label = escape(token.content || "查看图片")
        // Avoid contacting third parties until the reader explicitly opens a URL.
        const html = web.test(src) || src.startsWith("//")
            ? '<span class="remote">' + label + ' ↗</span>'
            : image(tokens, i, options, env, renderer)
        if (env.inLink || !src) return html
        return anchor(src.startsWith("//") ? "https:" + src : src, html)
    }

    const path = /^(?:(?:~|\.{1,2})?\/|[\w.\-\p{L}]+\/|[^\/]+\.(?:md|markdown|mdown|mkd|png|jpe?g|webp|gif|heic|avif|bmp|tiff?)$)/iu
    const hrefFor = text => text.split("/").map(encodeURIComponent).join("/")
    const code = rules.code_inline
    rules.code_inline = (tokens, i, options, env, renderer) => {
        const html = code(tokens, i, options, env, renderer)
        const value = tokens[i].content
        if (env.inLink || !value) return html
        if (web.test(value) || /^file:\/\/\//i.test(value)) return anchor(md.normalizeLink(value), html)
        return path.test(value) ? anchor(hrefFor(value), html) : html
    }
    // Link path tokens in prose without altering code blocks or existing anchors.
    rules.text = (tokens, i, options, env) => {
        const text = tokens[i].content
        if (env.inLink) return escape(text)
        return text.split(/([\s，。；：、（）()「」“”]+)/u).map(word => {
            const value = word.replace(/[.,;!?]+$/, "")
            if (!value || !path.test(value) || value === "/") return escape(word)
            return anchor(hrefFor(value), escape(value)) + escape(word.slice(value.length))
        }).join("")
    }
    return md
})()
