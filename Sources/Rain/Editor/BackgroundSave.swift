import AppCore
import Foundation
import os

// Only the worker writes the outcome before wait() completes. Explicit saves,
// renames and closing can join a pending write without waiting for a UI callback.
final class BackgroundSave {
    enum Outcome: Sendable {
        case written
        case conflict
        case failed(String)
    }

    let value: String
    private let operation: DispatchWorkItem
    private let result = OSAllocatedUnfairLock(initialState: Outcome.conflict)

    init(url: URL, base: String, value: String) {
        self.value = value
        let box = result
        operation = DispatchWorkItem {
            guard let disk = try? readUTF8File(url, limit: nil),
                  disk.utf8.elementsEqual(base.utf8) else { return }
            do {
                try value.write(to: url, atomically: true, encoding: .utf8)
                box.withLock { $0 = .written }
            } catch {
                box.withLock { $0 = .failed(error.localizedDescription) }
            }
        }
    }

    func start(completion: @escaping () -> Void) {
        operation.notify(queue: .main, execute: completion)
        DispatchQueue.global(qos: .utility).async(execute: operation)
    }

    func finish() -> Outcome {
        operation.wait()
        return result.withLock { $0 }
    }
}
