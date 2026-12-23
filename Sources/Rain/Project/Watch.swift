import Foundation

// Debounced kqueue watcher for a single file or directory descriptor.
final class Watch {
    private let source: DispatchSourceFileSystemObject
    private var pending: DispatchWorkItem?

    init?(_ url: URL, changed: @escaping () -> Void) {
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
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.16, execute: job)
        }
        source.resume()
    }

    deinit {
        pending?.cancel()
        source.cancel()
    }
}
