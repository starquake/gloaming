// A JSON value. The generators' settings are JSON objects whose fields only
// the Rust side knows, so the application carries them as they are.

import Foundation

enum JSON: Hashable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([JSON])
    case object([String: JSON])

    init(_ any: Any?) {
        switch any {
        case let number as NSNumber:
            // A Boolean is an NSNumber too; only its type tells them apart.
            if CFGetTypeID(number) == CFBooleanGetTypeID() {
                self = .bool(number.boolValue)
            } else {
                self = .number(number.doubleValue)
            }
        case let string as String: self = .string(string)
        case let array as [Any]: self = .array(array.map(JSON.init))
        case let object as [String: Any]: self = .object(object.mapValues(JSON.init))
        default: self = .null
        }
    }

    init(parsing text: String) {
        let data = Data(text.utf8)
        let any = try? JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed])
        self.init(any)
    }

    /// As Foundation's JSON types. Whole numbers stay whole, so the Rust
    /// side reads a seed or a count as one.
    var any: Any {
        switch self {
        case .null: return NSNull()
        case .bool(let value): return value
        case .number(let value):
            if value == value.rounded(), abs(value) < 9e15 { return Int64(value) }
            return value
        case .string(let value): return value
        case .array(let values): return values.map(\.any)
        case .object(let fields): return fields.mapValues(\.any)
        }
    }

    /// The text of the value, with the fields of objects in order, so the
    /// same value always gives the same text.
    var text: String {
        let options: JSONSerialization.WritingOptions = [.fragmentsAllowed, .sortedKeys]
        guard let data = try? JSONSerialization.data(withJSONObject: any, options: options)
        else { return "null" }
        return String(decoding: data, as: UTF8.self)
    }

    subscript(key: String) -> JSON {
        get {
            if case .object(let fields) = self { return fields[key] ?? .null }
            return .null
        }
        set {
            var fields: [String: JSON] = [:]
            if case .object(let old) = self { fields = old }
            fields[key] = newValue
            self = .object(fields)
        }
    }

    subscript(index: Int) -> JSON {
        if case .array(let values) = self, values.indices.contains(index) { return values[index] }
        return .null
    }

    var isNull: Bool { self == .null }
    var string: String? { if case .string(let value) = self { return value } else { return nil } }
    var bool: Bool? { if case .bool(let value) = self { return value } else { return nil } }
    var double: Double? { if case .number(let value) = self { return value } else { return nil } }
    var int: Int? { double.map { Int($0.rounded()) } }
    var array: [JSON] { if case .array(let values) = self { return values } else { return [] } }
    var strings: [String] { array.compactMap(\.string) }
}

extension JSON: ExpressibleByStringLiteral, ExpressibleByBooleanLiteral,
    ExpressibleByIntegerLiteral, ExpressibleByFloatLiteral, ExpressibleByArrayLiteral,
    ExpressibleByDictionaryLiteral, ExpressibleByNilLiteral
{
    init(stringLiteral value: String) { self = .string(value) }
    init(booleanLiteral value: Bool) { self = .bool(value) }
    init(integerLiteral value: Int) { self = .number(Double(value)) }
    init(floatLiteral value: Double) { self = .number(value) }
    init(arrayLiteral elements: JSON...) { self = .array(elements) }
    init(dictionaryLiteral elements: (String, JSON)...) {
        self = .object(Dictionary(elements, uniquingKeysWith: { _, last in last }))
    }
    init(nilLiteral: ()) { self = .null }
}
