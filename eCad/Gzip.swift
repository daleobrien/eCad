//
//  Gzip.swift
//  eCad
//
//  gzip (RFC 1952) using Foundation's built-in DEFLATE. NSData's `.zlib`
//  algorithm is raw DEFLATE (RFC 1951), so this only adds gzip's header,
//  CRC-32 and length. Files open with `gunzip -c drawing.ecad`.
//

import Foundation

enum Gzip {
    struct FormatError: LocalizedError {
        var errorDescription: String? { "The file isn't valid gzip data, or it is damaged." }
    }

    static func isGzip(_ data: Data) -> Bool {
        data.count >= 18 && data[data.startIndex] == 0x1f && data[data.startIndex + 1] == 0x8b
    }

    static func compress(_ data: Data) throws -> Data {
        let deflated = try (data as NSData).compressed(using: .zlib) as Data
        // Magic, DEFLATE, no flags, no timestamp, no extra flags, OS = Unix.
        var out = Data([0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03])
        out.append(deflated)
        appendLittleEndian(&out, crc32(data))
        appendLittleEndian(&out, UInt32(truncatingIfNeeded: data.count))
        return out
    }

    static func decompress(_ data: Data) throws -> Data {
        let bytes = [UInt8](data)
        guard bytes.count >= 18, bytes[0] == 0x1f, bytes[1] == 0x8b, bytes[2] == 0x08 else { throw FormatError() }
        let flags = bytes[3]
        var i = 10
        if flags & 0x04 != 0 {                      // FEXTRA
            guard i + 2 <= bytes.count else { throw FormatError() }
            i += 2 + (Int(bytes[i]) | Int(bytes[i + 1]) << 8)
        }
        for flag in [UInt8(0x08), 0x10] where flags & flag != 0 {  // FNAME, FCOMMENT
            while i < bytes.count && bytes[i] != 0 { i += 1 }
            i += 1
        }
        if flags & 0x02 != 0 { i += 2 }              // FHCRC
        guard i <= bytes.count - 8 else { throw FormatError() }

        let body = Data(bytes[i..<(bytes.count - 8)])
        let out = try (body as NSData).decompressed(using: .zlib) as Data
        guard readLittleEndian(bytes, at: bytes.count - 8) == crc32(out) else { throw FormatError() }
        return out
    }

    /// The original bytes: decompressed if gzip, unchanged otherwise (older
    /// files were plain JSON).
    static func unwrap(_ data: Data) throws -> Data {
        isGzip(data) ? try decompress(data) : data
    }

    // MARK: - CRC-32

    private static let table: [UInt32] = (0..<256).map { n -> UInt32 in
        var c = UInt32(n)
        for _ in 0..<8 { c = (c & 1) != 0 ? 0xEDB8_8320 ^ (c >> 1) : c >> 1 }
        return c
    }

    static func crc32(_ data: Data) -> UInt32 {
        var c: UInt32 = 0xFFFF_FFFF
        for byte in data { c = table[Int((c ^ UInt32(byte)) & 0xFF)] ^ (c >> 8) }
        return c ^ 0xFFFF_FFFF
    }

    private static func appendLittleEndian(_ data: inout Data, _ value: UInt32) {
        data.append(contentsOf: [UInt8(value & 0xFF), UInt8((value >> 8) & 0xFF),
                                 UInt8((value >> 16) & 0xFF), UInt8(value >> 24)])
    }

    private static func readLittleEndian(_ bytes: [UInt8], at i: Int) -> UInt32 {
        UInt32(bytes[i]) | UInt32(bytes[i + 1]) << 8 | UInt32(bytes[i + 2]) << 16 | UInt32(bytes[i + 3]) << 24
    }
}
