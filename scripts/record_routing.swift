// Records a video of eCad clearing a board's tracks and routing it again:
// the whole sheet, a zoom into the board, Delete All Tracks and Vias, Route.
//
//   make record-routing [FILE=drawing.ecad] [OUT=video.mp4]
//
// It opens eCad itself and works the mouse and keys, so leave them alone until
// it's done, about a minute. If another app comes to the front it stops. The
// drawing is a copy, and eCad runs with a home folder of its own, so neither
// your drawing nor your settings are touched.
//
// The app this runs from (Terminal, say) needs two permissions, both in System
// Settings ▸ Privacy & Security: Screen & System Audio Recording, and
// Accessibility. It asks for them the first time. Needs macOS 15.
//
// STOP=route, improve (as it comes) or combine is the Route card's Stop after.

import AppKit
import ScreenCaptureKit

struct Failure: Error, CustomStringConvertible {
  let description: String
  init(_ description: String) { self.description = description }
}

let environment = ProcessInfo.processInfo.environment
let files = FileManager.default

/// The window's contents: where they go on the screen, and how big they are.
let content = CGRect(x: 36, y: 72, width: 1440, height: 868)
let titleBar = 32.0

/// Where things are in contents that size, for the 36Keys sheet.
enum Spot {
  static let routeActivity = CGPoint(x: 17, y: 129)
  static let routeButton = CGPoint(x: 67, y: 546)  // in Actions
  static let middle = CGPoint(x: 888, y: 443)  // of the canvas
  static let aside = CGPoint(x: 1415, y: 790)  // off the board, while it routes
  /// How far to scroll, then zoom, to have the whole sheet in view.
  static let toSheet = CGVector(dx: -96, dy: 33)
  static let sheetZoom = 0.96
  /// What stays put as the board comes to the middle, and by how much.
  static let zoomAt = CGPoint(x: 1048, y: 204)
  static let boardZoom = 3.5
}

/// Seconds with nothing new drawn that say routing is over, and the most it may take.
let quiet = 4.0
let longest = 900.0

func pause(_ seconds: Double) async throws {
  try await Task.sleep(for: .seconds(seconds))
}

// MARK: The mouse and keys

/// Works the mouse and keys, in the contents' own coordinates.
@MainActor
final class Hands {
  let pid: pid_t
  private var at = Spot.middle

  init(pid: pid_t) { self.pid = pid }

  /// Stop, rather than click or type in something of the user's.
  private func checkInFront() throws {
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
    let front = (windows as? [[String: Any]])?.first { $0[kCGWindowLayer as String] as? Int == 0 }
    guard front?[kCGWindowOwnerPID as String] as? pid_t == pid else {
      throw Failure("eCad is no longer the app in front, so it stopped")
    }
  }

  private func mouse(_ type: CGEventType) throws {
    try checkInFront()
    let place = CGPoint(x: content.minX + at.x, y: content.minY + at.y)
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: place, mouseButton: .left)?
      .post(tap: .cghidEventTap)
  }

  /// Call `step` about 60 times a second with how much is done, eased, from 0 to 1.
  private func over(_ seconds: Double, _ step: (Double) throws -> Void) async throws {
    let began = Date()
    var t = 0.0
    while t < 1 {
      t = min(1, Date().timeIntervalSince(began) / seconds)
      try step(t * t * (3 - 2 * t))
      try await pause(1.0 / 60)
    }
  }

  func glide(to: CGPoint, _ seconds: Double = 0.8) async throws {
    let from = at
    try await over(seconds) { t in
      at = CGPoint(x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t)
      try mouse(.mouseMoved)
    }
  }

  func click(_ spot: CGPoint, _ seconds: Double = 0.8) async throws {
    try await glide(to: spot, seconds)
    try await pause(0.25)
    try mouse(.leftMouseDown)
    // Always let go again, whatever is in front by now.
    try? await pause(0.09)
    let place = CGPoint(x: content.minX + at.x, y: content.minY + at.y)
    CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: place, mouseButton: .left)?
      .post(tap: .cghidEventTap)
  }

  func scroll(_ by: CGVector, _ seconds: Double, flags: CGEventFlags = []) async throws {
    var (doneX, doneY) = (0.0, 0.0)
    try await over(seconds) { t in
      // Whole pixels, with what's left over kept for the next.
      let (x, y) = ((by.dx * t).rounded(), (by.dy * t).rounded())
      try checkInFront()
      let event = CGEvent(
        scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: Int32(y - doneY),
        wheel2: Int32(x - doneX), wheel3: 0)
      event?.flags = flags
      event?.post(tap: .cghidEventTap)
      (doneX, doneY) = (x, y)
    }
  }

  /// ⌘-scroll: eCad zooms by 1.1 for every 30 pixels.
  func zoom(_ times: Double, _ seconds: Double) async throws {
    try await scroll(CGVector(dx: 0, dy: 30 * log(times) / log(1.1)), seconds, flags: .maskCommand)
  }

  func key(_ code: CGKeyCode, text: String? = nil, flags: CGEventFlags = []) throws {
    try checkInFront()
    for down in [true, false] {
      let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
      event?.flags = flags
      if let text {
        let units = Array(text.utf16)
        event?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
      }
      // To eCad and nothing else.
      event?.postToPid(pid)
    }
  }

  func enter() throws { try key(36) }

  /// Run what ⌘K finds first for `words`.
  func command(_ words: String, letter: Double = 0.09, look: Double = 1) async throws {
    try key(40, text: "k", flags: .maskCommand)
    try await pause(0.7)
    for character in words {
      let code = character == " " ? 49 : Self.codes[character]
      guard let code else { throw Failure("No key for \(character)") }
      try key(code, text: String(character))
      try await pause(letter)
    }
    try await pause(look)
    try enter()
  }

  private static let codes: [Character: CGKeyCode] = [
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12,
    "w": 13, "e": 14, "r": 15, "y": 16, "t": 17, "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, "j": 38,
    "k": 40, "n": 45, "m": 46,
  ]
}

// MARK: The recording

/// Films eCad's windows, and nothing else on the screen.
final class Camera: NSObject, SCRecordingOutputDelegate, SCStreamOutput, @unchecked Sendable {
  private let lock = NSLock()
  private var drawn = Date()
  private var ended = false
  private var failure: Error?
  private var stream: SCStream?

  /// When eCad last drew something new.
  var lastDrawn: Date { lock.withLock { drawn } }

  func start(pid: pid_t, to out: URL) async throws {
    let shown = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
    let whole = content.insetBy(dx: 0, dy: -titleBar / 2).offsetBy(dx: 0, dy: -titleBar / 2)
    guard let app = shown.applications.first(where: { $0.processID == pid }),
      let display = shown.displays.first(where: { $0.frame.contains(whole) })
    else { throw Failure("Can't see eCad's window whole on one screen") }

    // By app, not window, so the question it asks is filmed too.
    let filter = SCContentFilter(display: display, including: [app], exceptingWindows: [])
    let how = SCStreamConfiguration()
    how.sourceRect = whole.offsetBy(dx: -display.frame.minX, dy: -display.frame.minY)
    let scale = Double(filter.pointPixelScale)
    how.width = Int(whole.width * scale)
    how.height = Int(whole.height * scale)
    how.minimumFrameInterval = CMTime(value: 1, timescale: 60)
    how.showsCursor = true

    let stream = SCStream(filter: filter, configuration: how, delegate: nil)
    try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: DispatchQueue(label: "frames"))
    let recording = SCRecordingOutputConfiguration()
    recording.outputURL = out
    recording.outputFileType = .mp4
    recording.videoCodecType = .h264
    try stream.addRecordingOutput(SCRecordingOutput(configuration: recording, delegate: self))
    try await stream.startCapture()
    self.stream = stream
  }

  func stop() async throws {
    try await stream?.stopCapture()
    // The file is whole once the recording says so.
    for _ in 0..<100 {
      let (ended, failure) = lock.withLock { (self.ended, self.failure) }
      if let failure { throw failure }
      if ended { return }
      try await pause(0.1)
    }
    throw Failure("The video never finished being written")
  }

  func stream(_: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of _: SCStreamOutputType) {
    // Complete: something changed. Idle: nothing did.
    let all = CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: false)
    let first = (all as? [[SCStreamFrameInfo: Any]])?.first
    guard let status = first?[.status] as? Int, status == SCFrameStatus.complete.rawValue else { return }
    lock.withLock { drawn = Date() }
  }

  func recordingOutputDidFinishRecording(_: SCRecordingOutput) { lock.withLock { ended = true } }
  func recordingOutput(_: SCRecordingOutput, didFailWithError error: Error) {
    lock.withLock { failure = error }
  }
}

// MARK: The film

func windowIsUp(_ pid: pid_t) -> Bool {
  let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]]
  return windows?.contains {
    $0[kCGWindowOwnerPID as String] as? pid_t == pid && $0[kCGWindowLayer as String] as? Int == 0
  } ?? false
}

@MainActor
func film(ecad: URL, drawing: URL, out: URL) async throws {
  let work = files.temporaryDirectory.appending(path: "ecad-record-\(UUID().uuidString)")
  defer { try? files.removeItem(at: work) }
  let state = work.appending(path: "Library/Application Support/eCad")
  try files.createDirectory(at: state, withIntermediateDirectories: true)
  let copy = work.appending(path: drawing.lastPathComponent)
  try files.copyItem(at: drawing, to: copy)
  let settings = [
    "window_state.txt": "\(content.minX) \(content.minY - titleBar) \(content.width) \(content.height)",
    // Lay what's routed without asking, and stop where the film is to.
    "lay-when-done.txt": "on",
    "route-button.txt": "open \(environment["STOP"] ?? "improve") laid not-pins neater",
  ]
  for (name, text) in settings {
    try text.write(to: state.appending(path: name), atomically: true, encoding: .utf8)
  }

  let app = Process()
  app.executableURL = ecad
  app.arguments = [copy.path]
  app.environment = environment.merging(["HOME": work.path]) { $1 }
  try app.run()
  defer {
    app.terminate()
    app.waitUntilExit()
  }
  let pid = app.processIdentifier
  for _ in 0..<100 where !windowIsUp(pid) { try await pause(0.1) }
  guard windowIsUp(pid) else { throw Failure("eCad didn't open a window") }
  try await pause(2.5)

  // Off camera: the Route panel open, Properties away, the whole sheet in view.
  let hands = Hands(pid: pid)
  try await hands.click(Spot.routeActivity, 0.2)
  try await pause(0.4)
  try await hands.command("show or hide properties", letter: 0.02, look: 0.3)
  try await hands.glide(to: Spot.middle, 0.2)
  try await hands.scroll(Spot.toSheet, 0.3)
  try await hands.zoom(Spot.sheetZoom, 0.3)
  try await pause(1.5)

  try? files.removeItem(at: out)
  let camera = Camera()
  try await camera.start(pid: pid, to: out)
  do {
    try await pause(2.5)
    try await hands.glide(to: Spot.zoomAt, 1)
    try await pause(0.3)
    try await hands.zoom(Spot.boardZoom, 2.2)
    try await pause(1.5)

    try await hands.command("delete all")
    try await pause(1.3)
    try hands.enter()  // Delete All, which the question offers first
    try await pause(2.5)

    try await hands.click(Spot.routeButton)
    let began = Date()
    try await pause(0.5)
    try await hands.glide(to: Spot.aside)
    while Date().timeIntervalSince(camera.lastDrawn) < quiet {
      guard Date().timeIntervalSince(began) < longest else { throw Failure("Routing is taking too long") }
      try await pause(0.1)
    }
    print(String(format: "Routed in %.1f s", camera.lastDrawn.timeIntervalSince(began)))
  } catch {
    try? await camera.stop()
    throw error
  }
  try await camera.stop()
  print("Wrote \(out.path)")
}

@MainActor
func main() async throws {
  _ = NSApplication.shared  // ScreenCaptureKit needs the window server
  let given = CommandLine.arguments.dropFirst().map { URL(filePath: $0) }
  guard given.count == 3 else { throw Failure("Usage: record_routing.swift ECAD DRAWING.ecad OUT.mp4") }
  for needed in given[given.startIndex...given.startIndex + 1] where !files.fileExists(atPath: needed.path) {
    throw Failure("\(needed.path) isn't there")
  }
  // Both ask, the first time.
  let films = CGRequestScreenCaptureAccess()
  let works = CGRequestPostEventAccess()
  guard films, works else {
    let missing = [films ? nil : "Screen & System Audio Recording", works ? nil : "Accessibility"]
    throw Failure(
      """
      not allowed yet. In System Settings ▸ Privacy & Security, turn on \
      \(missing.compactMap { $0 }.joined(separator: " and ")) for the app you ran this from, \
      then quit and open that app, and run this again
      """)
  }
  let out = given[given.startIndex + 2]
  try files.createDirectory(at: out.deletingLastPathComponent(), withIntermediateDirectories: true)
  try await film(ecad: given[given.startIndex], drawing: given[given.startIndex + 1], out: out)
}

do {
  try await main()
} catch {
  FileHandle.standardError.write(Data("record_routing: \(error)\n".utf8))
  exit(1)
}
