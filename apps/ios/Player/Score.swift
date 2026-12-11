import Foundation

enum Score: String, CaseIterable, Identifiable {
    case attic = "Attic"
    case foundry = "Foundry"

    var id: String { rawValue }

    func data() throws -> Data {
        guard let url = Bundle.main.url(forResource: rawValue.lowercased(), withExtension: "txt") else {
            throw PlayerError.missingScore
        }
        return try Data(contentsOf: url)
    }
}

enum PlayerError: LocalizedError {
    case missingScore, prepare, output

    var errorDescription: String? {
        switch self {
        case .missingScore: "The bundled score is missing."
        case .prepare: "The bundled score could not be prepared."
        case .output: "No audio output is available."
        }
    }
}
