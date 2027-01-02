import Foundation

// PostgreSQL adapter stub for Swift (fails closed when libpq/PostgresNIO is not linked).
// Reached through `native/swift/database/postgres.fate`.
enum postgres {
    static let unavailableReason = "swift-postgres-adapter-not-linked: link libpq or PostgresNIO to run PostgreSQL on Swift"

    static func isLinked() -> Bool { false }

    private static func markUnavailable(_ dock: Any) {
        guard let box = dock as? NSMutableDictionary else { return }
        box["linked"] = false
        box["state"] = "unavailable"
        box["error"] = unavailableReason
    }

    static func takeError(_ dock: Any) -> String {
        guard let box = dock as? NSMutableDictionary else { return unavailableReason }
        let msg = (box["error"] as? String) ?? ""
        box["error"] = ""
        return msg
    }

    static func poolState(_ dock: Any) -> String {
        guard let box = dock as? NSMutableDictionary else { return "unavailable" }
        if let linked = box["linked"] as? Bool, !linked { return "unavailable" }
        return (box["state"] as? String) ?? "unavailable"
    }

    static func makePool(_ url: String, _ limit: Int, _ idle: Int) -> Any {
        let box = NSMutableDictionary()
        box["url"] = url
        box["limit"] = limit
        box["idle"] = idle
        markUnavailable(box)
        return box
    }

    static func queryAll(_ dock: Any, _ sql: String, _ params: SeedList<Any>) async -> SeedList<Any> {
        _ = (sql, params)
        markUnavailable(dock)
        return SeedList<Any>([])
    }

    static func queryFirst(_ dock: Any, _ sql: String, _ params: SeedList<Any>) async -> Any {
        _ = (sql, params)
        markUnavailable(dock)
        return NSNull() as Any
    }

    static func execute(_ dock: Any, _ sql: String, _ params: SeedList<Any>) async -> Int {
        _ = (sql, params)
        markUnavailable(dock)
        return 0
    }

    static func checkoutClient(_ dock: Any) async -> Any {
        _ = dock
        let box = NSMutableDictionary()
        markUnavailable(box)
        return box
    }

    static func releaseClient(_ dock: Any) {
        (dock as? NSMutableDictionary)?["state"] = "closed"
    }

    static func discardClient(_ dock: Any) {
        (dock as? NSMutableDictionary)?["state"] = "closed"
    }

    static func close(_ dock: Any) async {
        (dock as? NSMutableDictionary)?["state"] = "closed"
    }
}
