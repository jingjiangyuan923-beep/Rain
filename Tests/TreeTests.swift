import AppKit

func explorerTests(in space:Workspace,directory:URL) throws {
    let project = directory.appendingPathComponent("测试项目 · 工作文档与项目目录长名称演示",isDirectory:true)
    let folder = project.appendingPathComponent("产品设计方案与中英文混合命名测试",isDirectory:true)
    let other = project.appendingPathComponent("Sources",isDirectory:true)
    for url in [folder,other] { try FileManager.default.createDirectory(at:url,withIntermediateDirectories:true) }
    let filename = "产品规划_QuarterlyRoadmapAndVersionNotes_第十二次评审_终稿.md"
    let source = folder.appendingPathComponent(filename)
    let note = "Rain drag test 🌧️"
    try note.write(to:source,atomically:true,encoding:.utf8)
    try "src".write(to:project.appendingPathComponent("VeryLongFileNameWithoutSpacesForTestingWrappingInTree.swift"),atomically:true,encoding:.utf8)
    let sidebar = space.sidebar, tree = sidebar.tree
    space.sideWidth = 228
    space.needsLayout = true
    sidebar.show(project)
    pump()
    precondition(sidebar.subviews.compactMap { $0 as? Action } == [sidebar.create, sidebar.refresh])
    precondition(sidebar.title.stringValue == project.lastPathComponent)
    func index(_ url: URL) -> Int {
        (0..<tree.numberOfRows).first { (tree.item(atRow:$0) as? Entry)?.url.lastPathComponent == url.lastPathComponent }!
    }
    func cell(_ url: URL) -> FileCell { tree.view(atColumn:0,row:index(url),makeIfNecessary:true) as! FileCell }
    let folderItem = tree.item(atRow:index(folder)) as! Entry
    let closedIcon = cell(folder).imageView!.image!.tiffRepresentation
    tree.expandItem(folderItem)
    pump()
    let openIcon = cell(folder).imageView!.image!.tiffRepresentation
    print("folder expanded",tree.isItemExpanded(folderItem), "changed icon",openIcon != closedIcon)
    precondition(openIcon != closedIcon && tree.numberOfRows == 4)
    let narrowHeight = tree.rect(ofRow:index(source)).height
    print("row heights", (0..<tree.numberOfRows).map { tree.rect(ofRow:$0).height })
    precondition(cell(source).textField!.stringValue == filename && narrowHeight > 26)
    func verifyWidth(_ width:CGFloat) {
        space.sideWidth = width
        space.needsLayout = true
        pump(0.2)
        precondition(sidebar.title.frame.maxX <= sidebar.create.frame.minX)
        precondition(sidebar.create.frame.maxX <= sidebar.refresh.frame.minX)
        for i in 0..<tree.numberOfRows {
            let text = (tree.view(atColumn:0,row:i,makeIfNecessary:true) as! FileCell).textField!
            let needed = text.cell!.cellSize(forBounds:NSRect(x:0,y:0,width:text.frame.width,height:10000)).height
            precondition(text.frame.width >= 55 && text.frame.height >= needed)
        }
    }
    verifyWidth(228)
    if ProcessInfo.processInfo.environment["RAIN_TEST_RENDER"] != nil {
        let rect = sidebar.bounds
        let rep = sidebar.bitmapImageRepForCachingDisplay(in:rect)!
        sidebar.cacheDisplay(in:rect,to:rep)
        try rep.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:".build/sidebar.png"))
    }
    verifyWidth(165)
    verifyWidth(540)
    precondition(tree.rect(ofRow:index(source)).height < narrowHeight)
    let fileItem = tree.item(atRow:index(source)) as! Entry
    let destination = directory.appendingPathComponent("Desktop",isDirectory:true)
    try FileManager.default.createDirectory(at:destination,withIntermediateDirectories:true)
    for entry in [fileItem,folderItem] {
        let writer = sidebar.outlineView(tree,pasteboardWriterForItem:entry) as! NSFilePromiseProvider
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        precondition(board.writeObjects([writer]))
        precondition(board.availableType(from:[.fileURL]) == nil)
        precondition(board.readObjects(forClasses:[NSFilePromiseReceiver.self],options:nil)?.count == 1)
        let delegate = writer.delegate!
        let name = delegate.filePromiseProvider(writer,fileNameForType:writer.fileType)
        precondition(name == entry.url.lastPathComponent)
        let output = destination.appendingPathComponent(name)
        var copied = false
        delegate.filePromiseProvider(writer, writePromiseTo:output) { error in copied = error == nil }
        let copy = entry.folder ? output.appendingPathComponent(filename) : output
        precondition(copied && (try? String(contentsOf:source,encoding:.utf8)) == note)
        precondition((try? String(contentsOf:copy,encoding:.utf8)) == note)
        try "keep".write(to:copy,atomically:true,encoding:.utf8)
        delegate.filePromiseProvider(writer,writePromiseTo:output) { error in precondition(error != nil) }
        precondition((try? String(contentsOf:copy,encoding:.utf8)) == "keep")
        precondition((try? String(contentsOf:source,encoding:.utf8)) == note)
    }
    let nested = folder.appendingPathComponent("子目录",isDirectory:true)
    try FileManager.default.createDirectory(at:nested,withIntermediateDirectories:true)
    pump(0.4)
    let nestedItem = tree.item(atRow:index(nested)) as! Entry
    tree.expandItem(nestedItem)
    pump(0.2)
    precondition(folderItem.watch != nil && nestedItem.watch != nil)
    tree.collapseItem(folderItem)
    pump(0.2)
    precondition(folderItem.watch == nil && nestedItem.watch == nil)
    precondition(cell(folder).imageView!.image!.tiffRepresentation == closedIcon)
    print("File and folder copy-only promises, collisions, original contents, wrapping, recursive watch cleanup, expand and collapse passed")
}

func fileManagementTests(in space: Workspace, directory: URL) throws {
    let sidebar = space.sidebar, tree = sidebar.tree
    let fm = FileManager.default
    let project = try ProjectFiles.create(in: directory, name: "文件操作", folder: true)
    let external = try ProjectFiles.create(in: directory, name: "外部项目", folder: true)
    let input = try ProjectFiles.create(in: external, name: "记录.txt", folder: false)
    try "外部原件".write(to: input, atomically: true, encoding: .utf8)
    func entry(_ url: URL) -> Entry {
        return (0..<tree.numberOfRows).compactMap { tree.item(atRow: $0) as? Entry }
            .first { $0.url.resolvingSymlinksInPath().path == url.resolvingSymlinksInPath().path }!
    }
    func fails(_ operation: () throws -> Void) {
        do { try operation(); preconditionFailure("Operation should fail") } catch {}
    }
    sidebar.show(project)
    pump(0.3)
    precondition(tree.numberOfRows == 0 && tree.registeredDraggedTypes.contains(.fileURL))
    let menu = NSMenu()
    sidebar.menuNeedsUpdate(menu)
    precondition(menu.items.map(\.title) == ["新建文件…", "新建文件夹…"])
    func makeDrop() -> TestDrop {
        let board = NSPasteboard.withUniqueName()
        precondition(board.writeObjects([input.resolvingSymlinksInPath() as NSURL, external.resolvingSymlinksInPath() as NSURL]))
        return TestDrop(board)
    }
    let drop = makeDrop()
    defer { drop.draggingPasteboard.releaseGlobally() }
    drop.draggingSourceOperationMask = .move
    precondition(sidebar.outlineView(tree, validateDrop: drop, proposedItem: nil, proposedChildIndex: 0).isEmpty)
    drop.draggingSourceOperationMask = [.copy, .move]
    precondition(sidebar.outlineView(tree, validateDrop: drop, proposedItem: nil, proposedChildIndex: 0) == .copy)
    precondition(sidebar.outlineView(tree, acceptDrop: drop, item: nil, childIndex: -1))
    pump()
    let folder = project.appendingPathComponent("外部项目", isDirectory: true)
    let local = project.appendingPathComponent("记录.txt")
    let inside = folder.appendingPathComponent("记录.txt")
    for url in [local, inside, input] {
        precondition((try? String(contentsOf: url, encoding: .utf8)) == "外部原件")
    }
    precondition(tree.numberOfRows == 2)
    let second = makeDrop()
    defer { second.draggingPasteboard.releaseGlobally() }
    precondition(sidebar.outlineView(tree, validateDrop: second, proposedItem: entry(folder), proposedChildIndex: -1) == .copy)
    precondition(sidebar.outlineView(tree, acceptDrop: second, item: entry(folder), childIndex: -1))
    pump()
    precondition(tree.isItemExpanded(entry(folder)))
    let copy = folder.appendingPathComponent("记录 副本.txt")
    precondition(fm.fileExists(atPath: copy.path))
    precondition(fm.fileExists(atPath: folder.appendingPathComponent("外部项目/记录.txt").path))
    fails { _ = try ProjectFiles.copy(project, into: folder) }
    fails { _ = try ProjectFiles.copy(folder, into: folder) }
    let link = directory.appendingPathComponent("alias")
    try fm.createSymbolicLink(at: link, withDestinationURL: folder)
    fails { _ = try ProjectFiles.copy(project, into: link) }
    for name in ["", "  ", ".", "..", "../x", "/etc", "a/b", "a\0b", "记录.txt"] {
        fails { _ = try ProjectFiles.create(in: project, name: name, folder: false) }
    }
    fails { try sidebar.rename(entry(inside), to: copy.lastPathComponent) }
    precondition((try? String(contentsOf: inside, encoding: .utf8)) == "外部原件")
    space.openFile(inside)
    pump()
    let doc = space.active!
    doc.text.insertText("修改", replacementRange: NSRange(location: 0, length: 0))
    try sidebar.rename(entry(inside), to: "新版.txt")
    pump()
    precondition(!doc.dirty && !doc.conflict && doc.url.lastPathComponent == "新版.txt")
    precondition((try? String(contentsOf: doc.url, encoding: .utf8)) == "修改外部原件")
    precondition(!fm.fileExists(atPath: inside.path))
    try sidebar.rename(entry(copy), to: "说明.md")
    pump()
    space.openFile(folder.appendingPathComponent("说明.md"))
    pump()
    let md = space.active!
    try sidebar.rename(entry(folder), to: "改名目录")
    pump()
    let moved = project.appendingPathComponent("改名目录", isDirectory: true)
    precondition(tree.isItemExpanded(entry(moved)))
    precondition(space.path.stringValue.contains("改名目录") && md.preview?.url == md.url)
    precondition(doc.url == moved.appendingPathComponent("新版.txt").resolvingSymlinksInPath())
    doc.text.insertText("继续", replacementRange: NSRange(location: 0, length: 0))
    precondition(doc.flushAutosave())
    precondition((try? String(contentsOf: doc.url, encoding: .utf8)) == "继续修改外部原件")
    precondition((try? String(contentsOf: input, encoding: .utf8)) == "外部原件")
    // Keep all test data under the temporary directory, including the trash.
    let bin = try ProjectFiles.create(in: directory, name: "临时回收站", folder: true)
    func recycle(_ url: URL) throws {
        try fm.moveItem(at: url, to: bin.appendingPathComponent(url.lastPathComponent))
    }
    doc.text.insertText("未保存", replacementRange: NSRange(location: 0, length: 0))
    try "另一版本".write(to: doc.url, atomically: true, encoding: .utf8)
    fails { try sidebar.trash(entry(moved), moveToTrash: recycle) }
    precondition(doc.dirty && doc.conflict && fm.fileExists(atPath: moved.path))
    doc.text.insertText(doc.base, replacementRange: NSRange(location: 0, length: doc.text.string.utf16.count))
    try sidebar.trash(entry(moved), moveToTrash: recycle)
    pump()
    precondition(!fm.fileExists(atPath: moved.path) && space.documents.isEmpty && space.active == nil)
    try sidebar.trash(entry(local), moveToTrash: recycle)
    pump()
    precondition(tree.numberOfRows == 0 && fm.fileExists(atPath: input.path))
    print("Import, collisions, recursive copy guards, creation, rename, document rebinding, conflicts and trash passed")
}

private final class TestDrop: NSObject, NSDraggingInfo {
    let draggingPasteboard: NSPasteboard
    init(_ board: NSPasteboard) { draggingPasteboard = board }
    var draggingDestinationWindow: NSWindow?
    var draggingSourceOperationMask: NSDragOperation = [.copy, .move]
    var draggingLocation: NSPoint = .zero
    var draggedImageLocation: NSPoint = .zero
    var draggedImage: NSImage?
    var draggingSource: Any?
    var draggingSequenceNumber = 1
    var draggingFormation: NSDraggingFormation = .none
    var animatesToDestination = false
    var numberOfValidItemsForDrop = 1
    var springLoadingHighlight: NSSpringLoadingHighlight = .none
    func slideDraggedImage(to screenPoint: NSPoint) {}
    func enumerateDraggingItems(options: NSDraggingItemEnumerationOptions, for view: NSView?, classes: [AnyClass],
                                searchOptions: [NSPasteboard.ReadingOptionKey: Any] = [:],
                                using block: (NSDraggingItem, Int, UnsafeMutablePointer<ObjCBool>) -> Void) {}
    func resetSpringLoading() {}
}
