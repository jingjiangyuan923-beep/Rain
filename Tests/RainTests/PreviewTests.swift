@testable import Rain
import AppKit
import Quartz
import PDFKit
import WebKit

func previewTests(in space:Workspace, directory:URL) throws {
    func wait(_ condition: () -> Bool) {
        for _ in 0..<150 {
            if condition() { return }
            pump(0.05)
        }
        precondition(condition(),"Preview timed out")
    }
    func load(_ name:String) -> Document {
        let url = directory.appendingPathComponent(name)
        space.openFile(url)
        wait { space.active?.url.path == url.resolvingSymlinksInPath().path }
        return space.active!
    }
    func inspect(_ doc: Document, js: String) -> String {
        wait { doc.preview?.web != nil && doc.preview?.web?.isLoading == false }
        var value:String?
        doc.preview?.web?.evaluateJavaScript(js) { result, error in
            value = result as? String ?? error?.localizedDescription ?? "empty"
        }
        wait { value != nil }
        print("preview result", value!)
        return value!
    }
    let delegate = App()
    delegate.menus()
    let menu = NSApp.mainMenu!.items.first { $0.submenu?.title == "终端" }!.submenu!
    let visible = menu.items.filter { !$0.isHidden }.map { $0.title }
    print("terminal menu",visible)
    precondition(visible == ["新建终端","切换左右分屏","重命名终端…","聚焦终端"])
    let photo = directory.appendingPathComponent("测试.JPEG")
    let originalPhoto = try Data(contentsOf: URL(fileURLWithPath: "Resources/Rain/RainIcon.jpg"))
    try originalPhoto.write(to: photo)
    let photoDoc = load(photo.lastPathComponent)
    wait { photoDoc.preview?.image != nil }
    let preview = photoDoc.preview!
    let viewerPhoto = preview.image!
    precondition(preview.mode.isHidden && !preview.editable && preview.kind == .image)
    precondition(viewerPhoto.picture.frame.width > 0 && viewerPhoto.contentSize.width >= viewerPhoto.picture.frame.width)
    let fitted = viewerPhoto.picture.frame
    preview.larger.run()
    precondition(viewerPhoto.picture.frame.width > fitted.width)
    preview.fit.run()
    precondition(viewerPhoto.picture.frame == fitted)
    preview.toggle()
    precondition(preview.showing && photoDoc.save() && !photoDoc.dirty)
    precondition((try? Data(contentsOf: photo)) == originalPhoto)
    try Data("invalid".utf8).write(to: photo, options: .atomic)
    photoDoc.checkDisk(fileEvent: true)
    wait { preview.image == nil && preview.notice.stringValue.contains("无法读取图片") }
    try originalPhoto.write(to: photo, options: .atomic)
    photoDoc.checkDisk(fileEvent: true)
    wait { preview.image != nil }
    space.close(photoDoc)
    let png = directory.appendingPathComponent("tiny.png")
    try Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")!.write(to: png)
    let tiny = load(png.lastPathComponent)
    wait { tiny.preview?.image != nil }
    precondition(tiny.preview?.image?.picture.image?.size == NSSize(width: 1, height: 1))
    space.close(tiny)
    print("Read-only JPEG and PNG preview, zoom, fit and reload OK")
    let mdFile = directory.appendingPathComponent("测试.markdown")
    try "# Preview\n\n**Rain**\n\n| A | B |\n|---|---|\n| 1 | 2 |".write(to:mdFile,atomically:true,encoding:.utf8)
    let md = load("测试.markdown")
    precondition(inspect(md,js:"document.querySelector('h1').innerText + '/' + document.querySelector('td').innerText") == "Preview/1")
    md.preview?.toggle()
    md.text.insertText("未保存",replacementRange:NSRange(location:2,length:7))
    precondition(md.dirty)
    md.preview?.toggle()
    pump(0.5)
    precondition(inspect(md,js:"document.querySelector('h1').innerText") == "未保存")
    precondition(md.dirty && md.save())
    precondition((try? String(contentsOf:mdFile,encoding:.utf8))?.contains("未保存") == true)
    let edit = """
    const area=document.querySelector('.ProseMirror');
    area.focus();
    const heading=document.querySelector('h1');
    const sel=window.getSelection(), range=document.createRange();
    range.selectNodeContents(heading);
    sel.removeAllRanges(); sel.addRange(range);
    document.execCommand('insertText',false,'直接修改标题');
    heading.innerText
    """
    precondition(inspect(md,js:edit) == "直接修改标题")
    wait { md.dirty && md.text.string.contains("# 直接修改标题") }
    md.preview?.command("undo")
    wait { md.text.string.hasPrefix("# 未保存") }
    md.preview?.command("redo")
    wait { md.text.string.hasPrefix("# 直接修改标题") }
    wait { !md.dirty && md.saveNotice == "已自动保存" }
    precondition(try! String(contentsOf:mdFile,encoding:.utf8) == "# 直接修改标题\n\n**Rain**\n\n| A | B |\n|---|---|\n| 1 | 2 |")
    md.preview?.toggle()
    precondition(md.text.string.hasPrefix("# 直接修改标题"))
    space.close(md)
    let more = directory.appendingPathComponent("混排.md")
    let initial = "# Notes\r\n\r\n- [x] 任务一\r\n- [ ] 任务二\r\n\r\n~~~swift\r\nlet answer = 42\r\n~~~\r\n\r\n| 值 | 备注 |\r\n|---|---|\r\n| 1 | 2 |\r\n"
    try initial.write(to:more,atomically:true,encoding:.utf8)
    let rich = load("混排.md")
    precondition(inspect(rich,js:"String(document.querySelector('input').checked)") == "true")
    let editCell = "(function(){"+edit.replacingOccurrences(of:"'h1'",with:"'td'").replacingOccurrences(of:"直接修改标题",with:"表格").replacingOccurrences(of:"heading.innerText",with:"return heading.innerText")+"})()"
    precondition(inspect(rich,js:editCell) == "表格")
    wait { rich.dirty }
    precondition(rich.text.string.contains("表格") && rich.text.string.contains("~~~swift\r\nlet answer = 42\r\n~~~"))
    space.close(rich)
    precondition((try? String(contentsOf:more,encoding:.utf8))?.contains("表格") == true)
    try "h1{color:rgb(42,135,150)}".write(to:directory.appendingPathComponent("local.css"),atomically:true,encoding:.utf8)
    try "<link rel='stylesheet' href='local.css'><h1>Hello</h1><script>document.title='ran'</script>".write(to:directory.appendingPathComponent("Test.htm"),atomically:true,encoding:.utf8)
    let html = load("Test.htm")
    precondition(inspect(html,js:"getComputedStyle(document.querySelector('h1')).color + document.title") == "rgb(42, 135, 150)")
    space.close(html)
    var box = CGRect(x:0,y:0,width:540,height:700)
    let path = directory.appendingPathComponent("Sample.pdf")
    let context = CGContext(path as CFURL,mediaBox:&box,nil)!
    for color in [NSColor.red,NSColor.blue] {
        context.beginPDFPage(nil)
        context.setFillColor(color.cgColor)
        context.fill(CGRect(x:40,y:600,width:460,height:65))
        context.endPDFPage()
    }
    context.closePDF()
    let doc = load("Sample.pdf")
    wait { doc.preview?.pdf?.count == 2 }
    precondition(doc.preview?.mode.isHidden == true)
    let viewer = doc.preview!.pdf!
    func pageColor() -> NSColor {
        pump(0.2)
        let bitmap = viewer.bitmapImageRepForCachingDisplay(in:viewer.bounds)!
        viewer.cacheDisplay(in:viewer.bounds,to:bitmap)
        let color = bitmap.colorAt(x:bitmap.pixelsWide/2,y:Int(14+67*(viewer.bounds.width-32)*viewer.zoom/540)*bitmap.pixelsHigh/Int(viewer.bounds.height))!
        return color.usingColorSpace(.sRGB)!
    }
    let red = pageColor()
    print("PDF first page",red)
    precondition(red.redComponent > 0.8 && red.blueComponent < 0.2)
    viewer.scale(1.15)
    let zoomed = pageColor()
    precondition(zoomed.redComponent > 0.8 && zoomed.blueComponent < 0.2)
    viewer.scale(1)
    let height = viewer.documentView!.bounds.height
    viewer.contentView.scroll(to:NSPoint(x:0,y:(height-14)/2))
    let blue = pageColor()
    print("PDF after zoom and scroll",blue)
    precondition(blue.blueComponent > 0.8 && blue.redComponent < 0.2)
    space.close(doc)
    let textPDF = Bundle.module.resourceURL!.appendingPathComponent("Fixtures/Pages.pdf")
    try FileManager.default.copyItem(at:textPDF,to:directory.appendingPathComponent("Pages.pdf"))
    let selectable = load("Pages.pdf")
    wait { selectable.preview?.pdf?.count == 2 }
    pump(0.25)
    let textViewer = selectable.preview!.pdf!
    let width = min(1000,textViewer.contentSize.width-32)
    let startX = (textViewer.contentSize.width-width)/2
    let y = 14 + (841.89-720)*width/595.28
    textViewer.selectText(from:CGPoint(x:startX+80*width/595.28,y:y),to:CGPoint(x:startX+237*width/595.28,y:y))
    print("PDF selected text",textViewer.selectedText ?? "nil")
    precondition(textViewer.selectedText?.contains("Rain PDF") == true)
    space.close(selectable)
    for ext in ["ppt","pptx","doc","docx"] {
        precondition(PreviewKind(URL(fileURLWithPath:"Sample."+ext)) == .office)
    }
    for name in ["Document.docx","Deck.pptx","Legacy.doc","Chart.pptx"] {
        let file = Bundle.module.resourceURL!.appendingPathComponent("Fixtures/" + name)
        precondition(FileManager.default.fileExists(atPath:file.path))
        try FileManager.default.copyItem(at:file,to:directory.appendingPathComponent(name))
        let original = try Data(contentsOf:file)
        let office = load(name)
        pump(0.8)
        let body = inspect(office,js:"document.body.innerText")
        if name == "Chart.pptx" {
            precondition(body.contains("Sales preview") && body.contains("Table content"))
            let dimensions = inspect(office,js:"Array.from(document.images,i=>i.getAttribute('src')+'='+i.naturalWidth+'x'+i.naturalHeight).join(',')")
            precondition(dimensions.contains(".pdf=") && !dimensions.contains("=0x0"))
        } else {
            precondition(body.contains(name == "Deck.pptx" ? "Rain Presentation" : "Rain Word Preview"))
        }
        precondition(inspect(office,js:"window.keep = 'stable'") == "stable")
        for _ in 0..<5 { office.checkDisk(fileEvent:true); pump(0.1) }
        precondition(inspect(office,js:"window.keep") == "stable")
        precondition(office.preview?.mode.isHidden == name.hasSuffix(".doc") && office.save())
        precondition((try? Data(contentsOf:office.url)) == original)
        print("Quick Look",name)
        if !name.hasSuffix(".doc") {
            office.preview!.toggle()
            let editor = office.preview!.session!
            wait { editor.failed || editor.message == "自动保存已开启" }
            print("office ready",editor.message)
            precondition(!editor.failed)
            var response: String?
            let edit = """
            const p = document.querySelector('.line')
            p.focus()
            const selection=getSelection(),r=document.createRange()
            r.selectNodeContents(p)
            selection.removeAllRanges()
            selection.addRange(r)
            document.execCommand('insertText',false,'轻量版编辑测试')
            p.innerText
            """
            editor.editor!.evaluateJavaScript(edit) { v,e in response = v as? String ?? e?.localizedDescription ?? "" }
            wait { response != nil }
            print("edited:",response!)
            precondition(response == "轻量版编辑测试")
            wait { editor.failed || editor.message == "已自动保存" }
            print("office save",editor.message)
            precondition(!editor.failed && !office.dirty && (try? Data(contentsOf:editor.backup!)) == original)
            if name == "Document.docx" {
                editor.editor!.evaluateJavaScript("""
                const para = document.querySelectorAll('.line')[1]
                para.focus()
                const picked = getSelection(), secondRange = document.createRange()
                secondRange.selectNodeContents(para)
                picked.removeAllRanges()
                picked.addRange(secondRange)
                document.querySelector('button[title=加粗]').click()
                const size = document.querySelector('select')
                size.dispatchEvent(new MouseEvent('mousedown'))
                size.value='18'
                size.dispatchEvent(new Event('change'))
                para.innerHTML
                """) { v,e in print("format result",v ?? "nil", e?.localizedDescription ?? "") }
                wait { editor.dirty }
                wait { !editor.dirty }
                // Verify rainCommand formatting & OOXML CT_RPr ordering (add u then i; must stay b < i < sz < u).
                office.preview!.command("underline")
                wait { editor.dirty }
                wait { !editor.dirty }
                office.preview!.command("italic")
                wait { editor.dirty }
                wait { !editor.dirty }
                let unzip = Process()
                let pipe = Pipe()
                unzip.executableURL = URL(fileURLWithPath:"/usr/bin/unzip")
                unzip.arguments = ["-p", office.url.path, "word/document.xml"]
                unzip.standardOutput = pipe
                try unzip.run()
                let xmlData = pipe.fileHandleForReading.readDataToEndOfFile()
                unzip.waitUntilExit()
                let xml = String(data:xmlData,encoding:.utf8) ?? ""
                let bPos = xml.range(of:"<w:b ")!.lowerBound
                let iPos = xml.range(of:"<w:i ")!.lowerBound
                let szPos = xml.range(of:"<w:sz ")!.lowerBound
                let uPos = xml.range(of:"<w:u ")!.lowerBound
                precondition(bPos < iPos && iPos < szPos && szPos < uPos, "OOXML CT_RPr order violated: \(xml)")
                print("OOXML CT_RPr order verified (b < i < sz < u)")
            }
            if ProcessInfo.processInfo.environment["RAIN_CAPTURE"] != nil {
                let location = URL(fileURLWithPath:".build/roundtrip-"+name)
                try Data(contentsOf:office.url).write(to:location)
            }
            if name == "Deck.pptx" {
                try original.write(to:office.url,options:.atomic)
                office.checkDisk(fileEvent:true)
                wait { editor.conflict }
                precondition((try? Data(contentsOf:office.url)) == original)
                print("External PPTX change detected, original content preserved")
                space.close(office)
                continue
            }
            if name == "Chart.pptx" {
                // Verify roundtrip preview first, then verify external deletion triggers conflict in edit mode.
                office.preview!.toggle()
                wait { office.preview?.web != nil && office.preview?.web?.isLoading == false }
                precondition(inspect(office,js:"document.body.innerText").contains("轻量版编辑测试"))
                office.preview!.toggle()
                let session2 = office.preview!.session!
                wait { session2.failed || session2.message == "自动保存已开启" }
                try FileManager.default.removeItem(at:office.url)
                office.checkDisk(fileEvent:true)
                wait { session2.conflict }
                print("External PPTX deletion conflict verified")
                space.close(office)
                continue
            }
            office.preview!.toggle()
            wait { office.preview?.web != nil && office.preview?.web?.isLoading == false }
            precondition(inspect(office,js:"document.body.innerText").contains("轻量版编辑测试"))
        }
        space.close(office)
    }
    print("Markdown, unsaved changes, HTML, CSS, PDF and file type routing OK")
}
