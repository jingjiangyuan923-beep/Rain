import Foundation

/// Escapes text and builds Content-Security-Policy-guarded HTML documents for previews.
package enum PreviewHTML {
    package static func escape(_ value: String) -> String {
        value
            .replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
    }

    package static func cspMeta(_ policy: String) -> String {
        "<meta http-equiv=\"Content-Security-Policy\" content=\"\(policy)\">"
    }

    package static func document(
        policy: String,
        head: String = "",
        body: String,
        quirksMode: Bool = false
    ) -> String {
        let doctype = quirksMode ? "" : "<!doctype html>"
        return "\(doctype)<html><head><meta charset=\"utf-8\">\(cspMeta(policy))\(head)</head><body>\(body)</body></html>"
    }
}
