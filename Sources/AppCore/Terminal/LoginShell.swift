import Darwin
import Foundation

/// Resolves the user's preferred login shell and derives its short display name.
package enum LoginShell {
    /// Default login shell used on macOS when no valid user shell is configured.
    package static let fallback = "/bin/zsh"

    /// Selects the first valid, executable absolute shell path from `accountShell` (from the user
    /// database) or `environment["SHELL"]`, falling back to `/bin/zsh`.
    package static func resolve(
        accountShell: String?,
        environment: [String: String],
        isExecutable: (String) -> Bool = { isExecutableFile(atPath: $0) }
    ) -> String {
        for candidate in [accountShell, environment["SHELL"]] {
            guard let raw = candidate?.trimmingCharacters(in: .whitespacesAndNewlines),
                  raw.hasPrefix("/"),
                  !raw.unicodeScalars.contains(where: { $0.properties.generalCategory == .control }),
                  isExecutable(raw) else { continue }
            return raw
        }
        return fallback
    }

    /// Resolves the current user's login shell against the live system account and `environment`.
    package static func resolve(
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> String {
        resolve(accountShell: currentAccountShell(), environment: environment)
    }

    /// Extracts a short program name (such as `zsh`, `fish`, or `bash`) from a shell path or `argv[0]`.
    package static func displayName(for shellPath: String) -> String {
        let trimmed = shellPath.trimmingCharacters(in: .whitespacesAndNewlines)
        let name = (trimmed as NSString).lastPathComponent
        let stripped = name.drop { $0 == "-" || $0 == "/" }
        return stripped.isEmpty ? "zsh" : String(stripped)
    }

    private static func isExecutableFile(atPath path: String) -> Bool {
        var isDirectory: ObjCBool = false
        return FileManager.default.fileExists(atPath: path, isDirectory: &isDirectory)
            && !isDirectory.boolValue
            && FileManager.default.isExecutableFile(atPath: path)
    }

    private static func currentAccountShell() -> String? {
        let capacity = max(Int(sysconf(_SC_GETPW_R_SIZE_MAX)), 4096)
        var buffer = [CChar](repeating: 0, count: capacity)
        var entry = passwd()
        var result: UnsafeMutablePointer<passwd>?
        guard getpwuid_r(getuid(), &entry, &buffer, buffer.count, &result) == 0,
              let pw = result,
              let shell = pw.pointee.pw_shell else {
            return nil
        }
        return String(cString: shell)
    }
}
