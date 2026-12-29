import AppCore
import AppKit
import RainKit

extension Explorer {
    func cancelImportPreview() {
        pendingImports.cancelPreview()
    }

    private func parent(of entry: Entry) -> Entry? {
        guard entry !== root, tree.row(forItem: entry) >= 0 else { return nil }
        return (tree.parent(forItem: entry) as? Entry) ?? root
    }

    private func container(for entry: Entry?) -> Entry? {
        guard let entry else { return root }
        return entry.folder ? entry : parent(of: entry)
    }

    private func refresh(_ directory: Entry, revealing url: URL?, expand: Bool = false) {
        guard directory === root || tree.row(forItem: directory) >= 0 else { return }
        directory.pendingReveal = url.map { ($0.lastPathComponent, expand) }
        if directory !== root && !tree.isItemExpanded(directory) {
            tree.expandItem(directory) // outlineViewItemDidExpand loads its children.
        } else {
            model.load(directory)
        }
    }

    // MARK: - Drag-and-drop import

    func outlineView(_ outlineView: NSOutlineView, validateDrop info: NSDraggingInfo,
                     proposedItem item: Any?, proposedChildIndex index: Int) -> NSDragOperation {
        guard info.draggingSource as? NSOutlineView !== tree,
              info.draggingSourceOperationMask.contains(.copy),
              info.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: Self.fileOptions),
              let directory = container(for: item as? Entry) else { return [] }
        tree.setDropItem(directory === root ? nil : directory, dropChildIndex: NSOutlineViewDropOnItemIndex)
        return .copy
    }

    func outlineView(_ outlineView: NSOutlineView, acceptDrop info: NSDraggingInfo,
                     item: Any?, childIndex index: Int) -> Bool {
        guard info.draggingSource as? NSOutlineView !== tree,
              info.draggingSourceOperationMask.contains(.copy),
              let directory = container(for: item as? Entry) else { return false }
        return importFiles(from: info.draggingPasteboard, into: directory)
    }

    private func importFiles(from board: NSPasteboard, into directory: Entry) -> Bool {
        guard let sources = board.readObjects(forClasses: [NSURL.self], options: Self.fileOptions) as? [URL],
              !sources.isEmpty, let root, directory.folder else { return false }
        let destination = directory.url
        pendingImports.begin(itemCount: sources.count)
        updateTitle()
        imports.async { [weak self, weak root, weak directory] in
            var last: URL?
            var errors = [String]()
            for source in sources {
                do {
                    last = try ProjectFiles.copy(source, into: destination)
                } catch {
                    errors.append("\(source.lastPathComponent) · \(error.localizedDescription)")
                }
            }
            DispatchQueue.main.async { [weak self, weak root, weak directory, last, errors] in
                guard let self else { return }
                if let root, self.root === root {
                    let preview = pendingImports.finish(lastCopy: last)
                    updateTitle()
                    if let directory, let last { refresh(directory, revealing: last) }
                    if directory != nil, let preview { picked(preview, true) }
                }
                if !errors.isEmpty {
                    _ = Alerts.choose(
                        "有 \(errors.count) 项未能复制到「\(destination.lastPathComponent)」",
                        detail: errors.prefix(5).joined(separator: "\n"),
                        choices: ["好"]
                    )
                }
            }
        }
        return true
    }

    // MARK: - Context menu & file operations

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        guard let entry = (tree.item(atRow: tree.clickedRow) as? Entry) ?? root else { return }
        populate(menu, for: entry)
    }

    func populate(_ menu: NSMenu, for entry: Entry) {
        func add(_ title: String, _ action: Selector) {
            let item = menu.addItem(withTitle: title, action: action, keyEquivalent: "")
            item.target = self
            item.representedObject = entry
        }
        add("新建文件…", #selector(newFile(_:)))
        add("新建文件夹…", #selector(newFolder(_:)))
        if entry !== root {
            menu.addItem(.separator())
            add("重命名…", #selector(askRename(_:)))
            add("移到废纸篓…", #selector(askTrash(_:)))
            menu.addItem(.separator())
            add("复制路径", #selector(copyPath(_:)))
            add("在访达中显示", #selector(revealInFinder(_:)))
        }
    }

    @objc private func newFile(_ item: NSMenuItem) { askCreate(item, folder: false) }
    @objc private func newFolder(_ item: NSMenuItem) { askCreate(item, folder: true) }

    private func askCreate(_ item: NSMenuItem, folder: Bool) {
        guard let entry = item.representedObject as? Entry, let directory = container(for: entry),
              let name = Alerts.askText(
                  folder ? "新建文件夹" : "新建文件",
                  detail: "位置  \(directory.url.path)",
                  initial: folder ? "未命名文件夹" : "未命名.txt",
                  confirm: "创建"
              ) else { return }
        do {
            let url = try ProjectFiles.create(in: directory.url, name: name, folder: folder)
            refresh(directory, revealing: url)
            if !folder && PreviewKind(url).isTextEditable { picked(url, true) }
        } catch { NSApp.presentError(error) }
    }

    @objc private func askRename(_ item: NSMenuItem) {
        guard let entry = item.representedObject as? Entry,
              let name = Alerts.askText(
                  entry.folder ? "重命名文件夹" : "重命名文件",
                  detail: "",
                  initial: entry.url.lastPathComponent,
                  confirm: "重命名"
              ) else { return }
        do { try rename(entry, to: name) } catch { NSApp.presentError(error) }
    }

    func rename(_ entry: Entry, to name: String) throws {
        guard let directory = parent(of: entry), name != entry.url.lastPathComponent else { return }
        let target = try ProjectFiles.destination(in: directory.url, name: name, folder: entry.folder)
        guard prepareChange(entry) else { throw ProjectFiles.Failure.unsaved }
        try ProjectFiles.rename(entry.url, to: target)
        didChange(entry, target)
        refresh(directory, revealing: target, expand: entry.folder && tree.isItemExpanded(entry))
    }

    @objc private func askTrash(_ item: NSMenuItem) {
        guard let entry = item.representedObject as? Entry,
              Alerts.confirm(
                  "将「\(entry.url.lastPathComponent)」移到废纸篓？",
                  detail: entry.folder ? "文件夹内的所有内容也会移到废纸篓。" : entry.url.path,
                  action: "移到废纸篓"
              ) else { return }
        do { try trash(entry) } catch { NSApp.presentError(error) }
    }

    func trash(_ entry: Entry, moveToTrash: (URL) throws -> Void = {
        try FileManager.default.trashItem(at: $0, resultingItemURL: nil)
    }) throws {
        guard let directory = parent(of: entry) else { return }
        guard prepareChange(entry) else { throw ProjectFiles.Failure.unsaved }
        try moveToTrash(entry.url)
        didChange(entry, nil)
        refresh(directory, revealing: nil)
    }

    @objc private func copyPath(_ item: NSMenuItem) {
        guard let entry = item.representedObject as? Entry else { return }
        tree.copyPath(of: entry)
    }

    @objc private func revealInFinder(_ item: NSMenuItem) {
        guard let entry = item.representedObject as? Entry else { return }
        NSWorkspace.shared.activateFileViewerSelecting([entry.url])
    }
}
