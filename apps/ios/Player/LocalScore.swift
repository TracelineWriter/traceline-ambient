import Foundation
import TracelineAmbientBridge

// The Rust score is immutable. Each playback run takes its own copy, and
// Swift retains this owner through every call that borrows the handle.
final class LocalScore: @unchecked Sendable {
    let handle: OpaquePointer
    let title: String

    init(url: URL) throws {
        guard url.isFileURL, ["tlscore", "tlambient", "txt"].contains(url.pathExtension.lowercased()) else {
            throw OpenError.message("Choose a .tlscore, .tlambient or score .txt file.")
        }
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }

        var coordinationError: NSError?
        var read: Result<Data, Error>?
        NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &coordinationError) { location in
            read = Result { try Data(contentsOf: location) }
        }
        if let coordinationError { throw coordinationError }
        guard let read else { throw OpenError.message("The score file could not be read.") }
        let text = try read.get()
        var diagnostic: UnsafeMutablePointer<CChar>?
        let parsed = text.withUnsafeBytes { bytes in
            ta_score_parse(bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, &diagnostic)
        }
        defer { if let diagnostic { ta_score_error_free(diagnostic) } }
        guard let parsed else {
            let detail = diagnostic.map { String(cString: $0) } ?? "The score could not be read."
            throw OpenError.message(detail)
        }
        handle = parsed
        let parsedTitle = String(cString: ta_score_title(parsed))
        title = parsedTitle.isEmpty ? url.deletingPathExtension().lastPathComponent : parsedTitle
    }

    deinit { ta_score_destroy(handle) }

    private enum OpenError: LocalizedError {
        case message(String)

        var errorDescription: String? {
            switch self { case .message(let text): text }
        }
    }
}
