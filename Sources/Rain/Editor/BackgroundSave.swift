import AppCore
import Foundation

// Only the worker touches the result until wait() completes. Explicit saves,
// renames and closing can join a pending write without waiting for a UI callback.
final class BackgroundSave {
    enum Outcome {
        case written
        case conflict
        case failed(Error)
    }

    let value: String
    private let operation: DispatchWorkItem
    private final class ResultBox { var outcome = Outcome.conflict }
    private let box = ResultBox()

    init(url: URL, base: String, value: String) {
        self.value = value
        operation = DispatchWorkItem { [box] in
            guard let disk = try? readUTF8File(url, limit: TextLimits.source),
                  disk.utf8.elementsEqual(base.utf8) else { return }
            do {
                try value.write(to: url, atomically: true, encoding: .utf8)
                box.outcome = .written
            } catch { box.outcome = .failed(error) }
        }
    }

    func start(completion: @escaping () -> Void) {
        operation.notify(queue: .main, execute: completion)
        DispatchQueue.global(qos: .utility).async(execute: operation)
    }

    func finish() -> Outcome {
        operation.wait()
        return box.outcome
    }
}
