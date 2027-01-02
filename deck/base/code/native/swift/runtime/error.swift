import Foundation

// Thin Swift exception downcast shim for `@fate/base/error`.
// Label formatting and cycle checks run in pure Term (`@fate/base/error/inspect`).
enum error {
    static func readExceptionFlow(_ raised: RaisedError) -> [String] {
        return raised.flow
    }

    static func exceptionBase(_ raised: RaisedError) -> Any {
        return raised.base ?? (() as Any)
    }

    static func causePresent(_ value: Any) -> Bool {
        return !(value is Void)
    }

    static func causeNext(_ value: Any) -> Any {
        return (value as? RaisedError)?.base ?? (() as Any)
    }

    static func causeForm(_ value: Any) -> String {
        return (value as? RaisedError)?.form ?? ""
    }

    static func causeNote(_ value: Any) -> String {
        if let entry = value as? RaisedError { return entry.note }
        return (value as? String) ?? ""
    }
}
