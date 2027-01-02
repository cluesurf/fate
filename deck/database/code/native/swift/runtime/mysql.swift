// minimal-shim-ok: Swift MySQL native runtime shim wrapping `MySQLNIO` with `fieldKeys` for unified `sql-row` decoding.
// Prepended via `bind mysql, name 'global:mysql'`.
import Foundation
#if canImport(MySQLNIO) && canImport(NIOCore) && canImport(NIOPosix) && canImport(NIOSSL)
import MySQLNIO
import NIOCore
import NIOPosix
import NIOSSL
#endif

enum mysql {
    static let unavailableReason = "MySQLNIO is not linked in this Swift build"

    static func isDriverLinked() -> Bool {
        #if canImport(MySQLNIO) && canImport(NIOCore) && canImport(NIOPosix) && canImport(NIOSSL)
        return true
        #else
        return false
        #endif
    }

    private static func setError(_ state: NSMutableDictionary, _ message: String, _ code: String, _ sqlState: String) {
        state["error"] = message
        state["errorCode"] = code
        state["sqlState"] = sqlState
    }

    private static func markUnavailable(_ state: NSMutableDictionary) {
        state["closed"] = true
        state["linked"] = false
        setError(state, unavailableReason, "driver_unavailable", "08001")
    }

    private static func clearError(_ state: NSMutableDictionary) {
        setError(state, "", "", "")
    }

    private static func takeField(_ handle: Any, _ key: String) -> String {
        guard let state = handle as? NSMutableDictionary else { return "" }
        let value = (state[key] as? String) ?? ""
        state[key] = ""
        return value
    }

    #if canImport(MySQLNIO)
    private static func bindParams(_ parameters: SeedList<Any>) -> [MySQLData] {
        parameters.data.map { item in
            if let s = item as? String { return MySQLData(string: s) }
            if let n = item as? Int { return MySQLData(int: n) }
            if let n64 = item as? Int64 { return MySQLData(int: Int(n64)) }
            if let d = item as? Double { return MySQLData(double: d) }
            if let b = item as? Bool { return MySQLData(bool: b) }
            return MySQLData.null
        }
    }
    #endif

    static func connect(
        _ host: String,
        _ port: Int,
        _ user: String,
        _ password: String,
        _ database: String,
        _ tls: Bool,
        _ maxConnections: Int,
        _ connectTimeoutMilliseconds: Int
    ) async -> Any {
        let state = NSMutableDictionary()
        state["host"] = host
        state["port"] = port
        state["user"] = user
        state["password"] = password
        state["database"] = database
        state["tls"] = tls
        state["maxConnections"] = maxConnections
        state["connectTimeoutMilliseconds"] = connectTimeoutMilliseconds
        clearError(state)
        state["linked"] = isDriverLinked()
        state["closed"] = !isDriverLinked()
        #if canImport(MySQLNIO) && canImport(NIOCore) && canImport(NIOPosix) && canImport(NIOSSL)
        do {
            let group = MultiThreadedEventLoopGroup(numberOfThreads: 1)
            let tlsConfig: TLSConfiguration? = tls ? TLSConfiguration.makeClientConfiguration() : nil
            let addr = try SocketAddress.makeAddressResolvingHost(host, port: port)
            let conn = try await MySQLConnection.connect(
                to: addr, username: user, database: database, password: password,
                tlsConfiguration: tlsConfig, on: group.next()
            ).get()
            state["group"] = group
            state["conn"] = conn
        } catch {
            state["closed"] = true
            setError(state, String(describing: error), "connection_failed", "08S01")
        }
        #else
        markUnavailable(state)
        #endif
        return state
    }

    static func close(_ handle: Any) async {
        guard let state = handle as? NSMutableDictionary else { return }
        state["closed"] = true
        #if canImport(MySQLNIO) && canImport(NIOPosix)
        if let conn = state["conn"] as? MySQLConnection {
            try? await conn.close().get()
            state.removeObject(forKey: "conn")
        }
        if let group = state["group"] as? MultiThreadedEventLoopGroup {
            try? await group.shutdownGracefully()
            state.removeObject(forKey: "group")
        }
        #endif
    }

    static func query(_ handle: Any, _ sql: String, _ parameters: SeedList<Any>) async -> [Any] {
        guard let state = handle as? NSMutableDictionary else { return [] }
        clearError(state)
        #if canImport(MySQLNIO)
        guard let conn = state["conn"] as? MySQLConnection else {
            setError(state, "MySQL connection is not open", "not_connected", "08003")
            return []
        }
        do {
            let rows = try await conn.query(sql, bindParams(parameters)).get()
            return rows.map { row in
                var dict: [String: String?] = [:]
                for col in row.columnDefinitions { dict[col.name] = row.column(col.name)?.string }
                return dict
            }
        } catch {
            setError(state, String(describing: error), "query_failed", "HY000")
            return []
        }
        #else
        _ = (sql, parameters)
        markUnavailable(state)
        return []
        #endif
    }

    static func execute(_ handle: Any, _ sql: String, _ parameters: SeedList<Any>) async -> Any {
        let empty: [String: Int] = ["affectedRows": 0, "insertId": 0, "warningCount": 0]
        guard let state = handle as? NSMutableDictionary else { return empty }
        clearError(state)
        #if canImport(MySQLNIO)
        guard let conn = state["conn"] as? MySQLConnection else {
            setError(state, "MySQL connection is not open", "not_connected", "08003")
            return empty
        }
        do {
            var affected = 0
            var insertId = 0
            _ = try await conn.query(sql, bindParams(parameters), onMetadata: { meta in
                affected = Int(meta.affectedRows)
                insertId = Int(meta.lastInsertID ?? 0)
            }).get()
            return ["affectedRows": affected, "insertId": insertId, "warningCount": 0]
        } catch {
            setError(state, String(describing: error), "execute_failed", "HY000")
            return empty
        }
        #else
        _ = (sql, parameters)
        markUnavailable(state)
        return empty
        #endif
    }

    static func resultAffected(_ raw: Any) -> Int { (raw as? [String: Int])?["affectedRows"] ?? 0 }
    static func resultInsertId(_ raw: Any) -> Int { (raw as? [String: Int])?["insertId"] ?? 0 }
    static func resultWarnings(_ raw: Any) -> Int { (raw as? [String: Int])?["warningCount"] ?? 0 }

    static func checkout(_ handle: Any) async -> Any {
        #if canImport(MySQLNIO) && canImport(NIOCore) && canImport(NIOPosix) && canImport(NIOSSL)
        return handle
        #else
        let state = (handle as? NSMutableDictionary) ?? NSMutableDictionary()
        markUnavailable(state)
        return state
        #endif
    }

    static func release(_ handle: Any) async { _ = handle }

    private static func runTxCommand(_ handle: Any, _ command: String, _ errorCode: String) async {
        guard let state = handle as? NSMutableDictionary else { return }
        #if canImport(MySQLNIO)
        if let conn = state["conn"] as? MySQLConnection {
            do { _ = try await conn.simpleQuery(command).get() }
            catch { setError(state, String(describing: error), errorCode, "25000") }
        } else {
            setError(state, "MySQL connection is not open", "not_connected", "08003")
        }
        #else
        _ = (command, errorCode)
        markUnavailable(state)
        #endif
    }

    static func begin(_ handle: Any) async { await runTxCommand(handle, "BEGIN", "transaction_begin_failed") }
    static func commit(_ handle: Any) async { await runTxCommand(handle, "COMMIT", "transaction_commit_failed") }
    static func rollback(_ handle: Any) async { await runTxCommand(handle, "ROLLBACK", "transaction_rollback_failed") }

    static func takeError(_ handle: Any) -> String { takeField(handle, "error") }
    static func takeErrorCode(_ handle: Any) -> String { takeField(handle, "errorCode") }
    static func takeSqlState(_ handle: Any) -> String { takeField(handle, "sqlState") }

    static func hasField(_ row: Any, _ name: String) -> Bool {
        (row as? [String: String?])?[name].flatMap { $0 } != nil
    }

    static func fieldKeys(_ row: Any) -> SeedList<String> {
        guard let dict = row as? [String: String?] else { return SeedList<String>([]) }
        return SeedList<String>(Array(dict.keys))
    }

    static func field(_ row: Any, _ name: String) -> String {
        (row as? [String: String?])?[name].flatMap { $0 } ?? ""
    }

    private static func trimmedField(_ row: Any, _ name: String) -> String? {
        guard let s = (row as? [String: String?])?[name].flatMap({ $0 })?.trimmingCharacters(in: .whitespacesAndNewlines), !s.isEmpty else {
            return nil
        }
        return s
    }

    static func isNumber(_ row: Any, _ name: String) -> Bool {
        guard let s = trimmedField(row, name), let d = Double(s) else { return false }
        return d.isFinite
    }

    static func toNumber(_ row: Any, _ name: String) -> Int {
        guard let s = trimmedField(row, name) else { return 0 }
        return Int(s) ?? Int(Double(s) ?? 0)
    }

    static func isBoolean(_ row: Any, _ name: String) -> Bool {
        guard let s = trimmedField(row, name)?.lowercased() else { return false }
        return s == "true" || s == "false" || s == "t" || s == "f" || s == "1" || s == "0"
    }

    static func toBoolean(_ row: Any, _ name: String) -> Bool {
        guard let s = trimmedField(row, name)?.lowercased() else { return false }
        return s == "true" || s == "t" || s == "1"
    }

    static func makeRow(_ keys: SeedList<String>, _ values: SeedList<String>, _ present: SeedList<Bool>) -> Any {
        var dict: [String: String?] = [:]
        for idx in 0..<keys.data.count {
            let isPresent = idx < present.data.count ? present.data[idx] : false
            dict[keys.data[idx]] = isPresent && idx < values.data.count ? values.data[idx] : nil
        }
        return dict
    }
}
