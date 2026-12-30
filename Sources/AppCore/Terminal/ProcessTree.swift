import Darwin
import Foundation

/// Snapshot of a local process identified by `(pid, birth)` so recycled PIDs are never signaled.
package struct ProcessNode: Sendable {
    package let pid: pid_t
    package let birth: UInt64
    package let zombie: Bool

    package init?(_ pid: pid_t) {
        guard pid > 1 else { return nil }
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout.size(ofValue: info))
        guard proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size) == size else { return nil }
        self.pid = pid
        birth = info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec
        zombie = info.pbi_status == 5 // SZOMB
    }

    package var alive: Bool { ProcessNode(pid)?.birth == birth }

    package var descendants: [ProcessNode] {
        guard alive else { return [] }
        var ids = [pid_t](repeating: 0, count: 1024)
        // proc_listchildpids returns the number of PIDs written (not bytes).
        let count = ids.withUnsafeMutableBytes { proc_listchildpids(pid, $0.baseAddress, Int32($0.count)) }
        guard count > 0 else { return [] }
        return ids.prefix(min(ids.count, Int(count))).compactMap(ProcessNode.init).flatMap { $0.descendants + [$0] }
    }

    package func signal(_ sig: Int32) {
        if alive { kill(pid, sig) }
    }

    /// A pipeline lookup may traverse an entire process tree. Keep it off the UI thread.
    @concurrent
    static func foregroundProgram(group: pid_t, shell: pid_t) async -> String? {
        if let leader = ProcessNode(group), !leader.zombie, let name = ProcessNode.processName(for: group) {
            return name
        }
        // In pipelines where the group leader already exited (or became a zombie), pick a live member of the same group.
        guard let root = ProcessNode(shell),
              let active = root.descendants.first(where: { !$0.zombie && getpgid($0.pid) == group }) else { return nil }
        return ProcessNode.processName(for: active.pid)
    }

    package static func processName(for pid: pid_t) -> String? {
        var bytes = [CChar](repeating: 0, count: 256)
        let count = bytes.withUnsafeMutableBytes { proc_name(pid, $0.baseAddress, UInt32($0.count)) }
        guard count > 0 else { return nil }
        return String(decoding: bytes.prefix(Int(count)).map { UInt8(bitPattern: $0) }, as: UTF8.self)
    }

    package static func workingDirectory(for pid: pid_t) -> String? {
        guard pid > 1 else { return nil }
        var info = proc_vnodepathinfo()
        let size = Int32(MemoryLayout.size(ofValue: info))
        guard proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, &info, size) == size else { return nil }
        let path = withUnsafeBytes(of: info.pvi_cdir.vip_path) {
            String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self)
        }
        return FileManager.default.isExecutableFile(atPath: path) ? path : nil
    }
}

/// Manages graceful termination (SIGTERM -> SIGHUP -> SIGKILL escalation) of shell process trees.
@MainActor
package final class ProcessReaper {
    private var stopping = [ProcessNode]()

    package init() {}

    package func stop(_ shells: [ShellView], quitting: Bool) {
        var batch = [ProcessNode]()
        for shell in shells {
            shell.onExit = nil
            if let root = ProcessNode(shell.process.shellPid) {
                let children = root.descendants
                children.forEach { $0.signal(SIGTERM) }
                batch += children + [root]
                root.signal(SIGHUP)
            }
            if shell.process.running { shell.terminate() }
        }
        stopping += batch
        let pending = quitting ? stopping : batch
        let escalate: @MainActor @Sendable () -> Void = { [weak self] in
            pending.forEach { $0.signal(SIGKILL) }
            self?.stopping.removeAll { !$0.alive }
        }
        if quitting {
            for _ in 0..<35 where pending.contains(where: { $0.alive }) { usleep(10_000) }
            escalate()
        } else if !pending.isEmpty {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.7, execute: escalate)
        }
    }
}
