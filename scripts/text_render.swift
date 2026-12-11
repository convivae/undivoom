// Render text lines into RGB888 frames (top-down rows) for the 0x8B path.
// The MiniToo panel is 160x128 (verified on hardware).
//
// Build:  swiftc scripts/text_render.swift -o scripts/bin/text_render
// Usage:  text_render --out frames.raw [--width 160] [--height 128]
//                     [--size 16] [--color FFFFFF] [--bg 000000] [--font "PingFang SC"]
//         lines are read from stdin, one frame per line
//
// Output is width*height*3 bytes per line, concatenated, rows top-down, RGB order.
// Uses CoreGraphics + CoreText only (no AppKit), so it works from a plain CLI.

import CoreGraphics
import CoreText
import Foundation

func parseArgs() -> [String: String] {
    var out: [String: String] = [:]
    var args = Array(CommandLine.arguments.dropFirst())
    while let key = args.first {
        args.removeFirst()
        guard key.hasPrefix("--") else { continue }
        let name = String(key.dropFirst(2))
        if let value = args.first {
            args.removeFirst()
            out[name] = value
        } else {
            out[name] = ""
        }
    }
    return out
}

func hexRGB(_ hex: String) -> (CGFloat, CGFloat, CGFloat) {
    var value: UInt32 = 0
    let cleaned = hex.hasPrefix("#") ? String(hex.dropFirst()) : hex
    Scanner(string: cleaned).scanHexInt32(&value)
    return (
        CGFloat((value >> 16) & 0xFF) / 255.0,
        CGFloat((value >> 8) & 0xFF) / 255.0,
        CGFloat(value & 0xFF) / 255.0
    )
}

let opts = parseArgs()
let width = Int(opts["width"] ?? "160") ?? 160
let height = Int(opts["height"] ?? "128") ?? 128
let fontSize = CGFloat(Double(opts["size"] ?? "16") ?? 16)
let (fr, fg, fb) = hexRGB(opts["color"] ?? "FFFFFF")
let (br, bg, bb) = hexRGB(opts["bg"] ?? "000000")
let outPath = opts["out"] ?? "/dev/stdout"

let fontNames = [opts["font"] ?? "PingFang SC", "PingFang SC", "Hiragino Sans GB", "STHeiti", "Songti SC"]
var ctFont: CTFont?
for name in fontNames {
    let candidate = CTFontCreateWithName(name as CFString, fontSize, nil)
    let actual = CTFontCopyPostScriptName(candidate) as String
    if !actual.isEmpty {
        ctFont = candidate
        break
    }
}
if ctFont == nil { ctFont = CTFontCreateUIFontForLanguage(.system, fontSize, nil as CFString?) }

let stdinText = String(data: FileHandle.standardInput.readDataToEndOfFile(), encoding: .utf8) ?? ""
let lines = stdinText
    .split(separator: "\n", omittingEmptySubsequences: false)
    .map(String.init)
    .filter { !$0.isEmpty }

let space = CGColorSpace(name: CGColorSpace.sRGB)!
let bytesPerRow = width * 4
let textColor = CGColor(colorSpace: space, components: [fr, fg, fb, 1.0])!
let bgColor = CGColor(colorSpace: space, components: [br, bg, bb, 1.0])!

var output = Data()

for line in lines {
    var buffer = [UInt8](repeating: 0, count: bytesPerRow * height)
    guard let ctx = buffer.withUnsafeMutableBytes({ raw -> CGContext? in
        CGContext(
            data: raw.baseAddress,
            width: width,
            height: height,
            bitsPerComponent: 8,
            bytesPerRow: bytesPerRow,
            space: space,
            bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
        )
    }) else {
        FileHandle.standardError.write(Data("bitmap context failed\n".utf8))
        exit(1)
    }

    ctx.setFillColor(bgColor)
    ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))

    let attrs: [CFString: Any] = [
        kCTFontAttributeName: ctFont!,
        kCTForegroundColorAttributeName: textColor,
    ]

    // Greedy wrap by measured width, then centre the block vertically.
    let maxWidth = CGFloat(width) - 4
    var rows: [String] = []
    for paragraph in line.split(separator: "\n", omittingEmptySubsequences: false) {
        var current = ""
        for ch in paragraph {
            let candidate = current + String(ch)
            let test = CFAttributedStringCreate(nil, candidate as CFString, attrs as CFDictionary)!
            let testLine = CTLineCreateWithAttributedString(test)
            let w = CTLineGetTypographicBounds(testLine, nil, nil, nil)
            if w > maxWidth && !current.isEmpty {
                rows.append(current)
                current = String(ch)
            } else {
                current = candidate
            }
        }
        rows.append(current)
    }
    rows = rows.filter { !$0.isEmpty }
    if rows.isEmpty { rows = [" "] }

    let ascent = CTFontGetAscent(ctFont!)
    let descent = CTFontGetDescent(ctFont!)
    let leading = CTFontGetLeading(ctFont!)
    let lineHeight = ascent + descent + leading
    let totalHeight = CGFloat(rows.count) * lineHeight
    let firstBaseline = (CGFloat(height) + totalHeight) / 2 - ascent

    for (index, rowText) in rows.enumerated() {
        let attributed = CFAttributedStringCreate(nil, rowText as CFString, attrs as CFDictionary)!
        let ctLine = CTLineCreateWithAttributedString(attributed)
        let rowWidth = CTLineGetTypographicBounds(ctLine, nil, nil, nil)
        let x = max(0, (CGFloat(width) - rowWidth) / 2)
        let y = firstBaseline - CGFloat(index) * lineHeight
        ctx.textPosition = CGPoint(x: x, y: y)
        CTLineDraw(ctLine, ctx)
    }

    // CGBitmapContext data is already top-down (row 0 = top of the image).
    var frameBytes = Data(capacity: width * height * 3)
    for y in 0..<height {
        let rowStart = y * bytesPerRow
        for x in 0..<width {
            let p = rowStart + x * 4
            frameBytes.append(buffer[p])
            frameBytes.append(buffer[p + 1])
            frameBytes.append(buffer[p + 2])
        }
    }
    output.append(frameBytes)
}

do {
    try output.write(to: URL(fileURLWithPath: outPath))
} catch {
    FileHandle.standardError.write(Data("write failed: \(error)\n".utf8))
    exit(1)
}
