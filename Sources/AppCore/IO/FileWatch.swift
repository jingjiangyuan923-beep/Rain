import Foundation

/// Debounced kqueue watcher for a single file or directory descriptor.
package final class FileWatch {
    private let source: DispatchSourceFileSystemObject
    private var pending: DispatchWorkItem?

    package init?(_ url: URL, debounce: TimeInterval = 0.16, changed: @escaping () -> Void) {
        let fd = open(url.path, O_EVTONLY)
        guard fd >= 0 else { return nil }
        source = DispatchSource.makeFileSystemObjectSource(
            fileDescriptor: fd,
            eventMask: [.write, .delete, .rename, .extend, .attrib],
            queue: .main
        )
        source.setCancelHandler { close(fd) }
        source.setEventHandler { [weak self] in
            self?.pending?.cancel()
            let job = DispatchWorkItem(block: changed)
            self?.pending = job
            DispatchQueue.main.asyncAfter(deadline: .now() + debounce, execute: job)
        }
        source.resume()
    }

    deinit {
        pending?.cancel()
        source.cancel()
    }
}
