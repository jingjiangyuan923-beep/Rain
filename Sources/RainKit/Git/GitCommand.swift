import Darwin
import Foundation
import os

/// Runs the system Git with a fixed, side-effect-free configuration and a hard deadline.
package enum GitCommand {
    package enum Result: Equatable, Sendable {
        case output(Data)
        /// Git exited with a non-zero status or could not be launched.
        case failed
        /// Git did not finish in time and was terminated.
        case timedOut
    }

    /// Long enough for a cold `git status` on a large repository, short enough that a
    /// stalled network volume or a stuck process cannot freeze the repository's badges.
    package static let statusTimeout: TimeInterval = 15
    /// Time between SIGTERM and SIGKILL once the deadline has passed.
    package static let terminationGrace: TimeInterval = 1

    private static let executable = URL(fileURLWithPath: "/usr/bin/git")

    /// Read-only status arguments: no optional locks, hooks or fsmonitor daemons, and
    /// literal pathspecs so metacharacters in file names cannot widen a partial refresh.
    package static func statusArguments(root: URL, paths: [String]) -> [String] {
        ["--no-optional-locks", "--literal-pathspecs", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null",
         "-C", root.path, "status", "--porcelain=v1", "-z", "--branch", "--untracked-files=all",
         "--ignore-submodules=dirty", "--ignored=matching", "--"] + paths
    }

    /// A minimal environment: a fixed PATH and locale, and no terminal prompts or lazy fetches.
    package static func environment(home: String = NSHomeDirectory()) -> [String: String] {
        ["PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "HOME": home,
         "LC_ALL": "C", "GIT_TERMINAL_PROMPT": "0", "GIT_NO_LAZY_FETCH": "1"]
    }

    package static func status(at root: URL, paths: [String] = [], timeout: TimeInterval = statusTimeout) -> Result {
        run(statusArguments(root: root, paths: paths), timeout: timeout)
    }

    /// Runs Git and collects standard output. Blocks the calling thread, so call it off the
    /// main actor. Output is drained while Git runs, so a large status cannot fill the pipe.
    ///
    /// After `timeout` the process receives SIGTERM, then SIGKILL after `terminationGrace`.
    /// The call returns `.timedOut` even if the process is stuck in uninterruptible IO, so a
    /// hung repository never blocks its next refresh.
    static func run(_ arguments: [String], timeout: TimeInterval) -> Result {
        let process = Process()
        process.executableURL = executable
        process.arguments = arguments
        process.environment = environment()
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice

        // Both the end of output and the process exit must arrive before the result is complete.
        let finished = DispatchGroup()
        let state = OSAllocatedUnfairLock(initialState: (output: Data(), reachedEnd: false))
        finished.enter()
        finished.enter()
        pipe.fileHandleForReading.readabilityHandler = { handle in
            let chunk = handle.availableData
            let ended = state.withLock { state -> Bool in
                guard !state.reachedEnd else { return false }
                if chunk.isEmpty {
                    state.reachedEnd = true
                    return true
                }
                state.output.append(chunk)
                return false
            }
            if ended {
                handle.readabilityHandler = nil
                finished.leave()
            }
        }
        process.terminationHandler = { _ in finished.leave() }

        do {
            try process.run()
        } catch {
            pipe.fileHandleForReading.readabilityHandler = nil
            return .failed
        }

        guard finished.wait(timeout: .now() + timeout) == .success else {
            let pid = process.processIdentifier
            if process.isRunning { process.terminate() }
            if finished.wait(timeout: .now() + terminationGrace) == .timedOut, process.isRunning {
                kill(pid, SIGKILL)
            }
            return .timedOut
        }
        guard process.terminationStatus == 0 else { return .failed }
        return .output(state.withLock { $0.output })
    }
}
