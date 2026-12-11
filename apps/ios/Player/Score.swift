import Foundation

struct Score: Equatable, Identifiable {
    let id: String
    let title: String

    static let attic = Self(id: "attic", title: "Attic")
    static let bundled = [
        attic,
        Self(id: "blazing-rides-1", title: "Blazing Rides I: the oath"),
        Self(id: "blazing-rides-2", title: "Blazing Rides II: the riders"),
        Self(id: "blazing-rides-3", title: "Blazing Rides III: the return"),
        Self(id: "blazing-rides-4", title: "Blazing Rides IV: the ascent"),
        Self(id: "braid", title: "Braid"),
        Self(id: "chapel", title: "Chapel"),
        Self(id: "cloister", title: "Cloister"),
        Self(id: "daemon-eleison", title: "Daemon Eleison"),
        Self(id: "distance", title: "Distance"),
        Self(id: "drift", title: "Drift"),
        Self(id: "foundry", title: "Foundry"),
        Self(id: "halo", title: "Halo"),
        Self(id: "lantern", title: "Lantern"),
        Self(id: "mirage", title: "Mirage"),
        Self(id: "nebula-1", title: "Nebula"),
        Self(id: "nebula-2", title: "Nebula II"),
        Self(id: "nebula-3", title: "Nebula III"),
        Self(id: "nebula-4", title: "Nebula IV"),
        Self(id: "nebula-5", title: "Nebula V"),
        Self(id: "nebula-6", title: "Nebula VI"),
        Self(id: "nebula-7", title: "Nebula VII"),
        Self(id: "nebula-8", title: "Nebula VIII"),
        Self(id: "nebula-run", title: "Nebula, the run"),
        Self(id: "shapes", title: "Shapes"),
        Self(id: "shore", title: "Shore"),
        Self(id: "solstice-1", title: "Solstice"),
        Self(id: "solstice-2", title: "Solstice, part two: the lion"),
        Self(id: "solstice-3", title: "Solstice, finale"),
        Self(id: "swell", title: "Swell"),
        Self(id: "tide", title: "Tide"),
    ]

    func url() throws -> URL {
        for suffix in ["tlambient", "txt"] {
            if let url = Bundle.main.url(forResource: id, withExtension: suffix) { return url }
        }
        throw PlayerError.missingScore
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
