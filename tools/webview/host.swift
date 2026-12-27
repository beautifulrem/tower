// host <absolute path of index.html> <scene>: opens a real WKWebView and prints what the page measured, one JSON object a line.
import Cocoa
import WebKit

func fail(_ why: String, _ code: Int32) -> Never {
  FileHandle.standardError.write(Data((why + "\n").utf8))
  exit(code)
}

var clock = mach_timebase_info_data_t()
mach_timebase_info(&clock)

/// The CPU time a process has used so far, in seconds, and its memory, in MB.
func use(_ pid: pid_t) -> (cpu: Double, mb: Double) {
  var r = rusage_info_v4()
  let ok = withUnsafeMutablePointer(to: &r) { $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) } }
  guard ok == 0 else { fail("cannot read what process \(pid) uses", 1) }
  return (Double(r.ri_user_time + r.ri_system_time) * Double(clock.numer) / Double(clock.denom) / 1e9, Double(r.ri_phys_footprint) / 1_048_576)
}

final class Host: NSObject, WKScriptMessageHandler {
  weak var web: WKWebView!
  func pid(_ key: String) -> pid_t { (web.value(forKey: key) as? NSNumber)?.int32Value ?? 0 }
  func say(_ s: String) { print(s); fflush(stdout) }
  func back() { web.evaluateJavaScript("window.__native()") }

  func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
    guard let s = m.body as? String, let d = try? JSONSerialization.jsonObject(with: Data(s.utf8)) as? [String: Any], let name = d["name"] as? String else { return }
    switch name {
    case "native": d["body"] as? String == "wheel" ? wheel() : cpu(8)
    case "end":
      say(String(format: "{\"name\":\"memory\",\"body\":{\"pageMb\":%.0f}}", use(pid("_webProcessIdentifier")).mb))
      exit(0)
    case "error": fail(s, 1)
    default: say(s)
    }
  }

  func cpu(_ seconds: Double) {
    let page = pid("_webProcessIdentifier"), gpu = pid("_gpuProcessIdentifier"), from = (use(page).cpu, use(gpu).cpu)
    DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [self] in
      say(String(format: "{\"name\":\"cpu\",\"body\":{\"pageCpuPercent\":%.2f,\"gpuCpuPercent\":%.2f}}", (use(page).cpu - from.0) / seconds * 100, (use(gpu).cpu - from.1) / seconds * 100))
      back()
    }
  }

  /// A real wheel event of 400 px every 1/60 s, down to the end.
  func wheel() {
    let height = NSScreen.screens[0].frame.height
    var last = -1.0, still = 0, n = 0
    Timer.scheduledTimer(withTimeInterval: 1 / 60, repeats: true) { [self] timer in
      let e = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: -400, wheel2: 0, wheel3: 0)!
      e.location = CGPoint(x: 500, y: height - 400)
      web.scrollWheel(with: NSEvent(cgEvent: e)!)
      n += 1
      if n % 20 != 0 { return }
      web.evaluateJavaScript("document.getElementById('sc').scrollTop") { v, _ in
        let y = (v as? NSNumber)?.doubleValue ?? 0
        still = y == last ? still + 1 : 0
        last = y
        if still > 2 && timer.isValid { timer.invalidate(); self.back() }
      }
    }
  }
}

let a = CommandLine.arguments
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let host = Host()
let config = WKWebViewConfiguration()
config.userContentController.add(host, name: "probe")
let size = NSSize(width: 1440, height: 900), screen = NSScreen.main!.frame
let web = WKWebView(frame: NSRect(origin: .zero, size: size), configuration: config)
host.web = web
// Paints also while the screen is locked: without frames there is nothing to measure.
web.setValue(false, forKey: "windowOcclusionDetectionEnabled")
let window = NSWindow(contentRect: NSRect(x: screen.maxX - 4, y: screen.minY + 4 - size.height, width: size.width, height: size.height), styleMask: .borderless, backing: .buffered, defer: false)
window.contentView = web
window.level = .floating
window.ignoresMouseEvents = true
window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
window.orderFrontRegardless()
var url = URLComponents(url: URL(fileURLWithPath: a[1]), resolvingAgainstBaseURL: false)!
url.fragment = a[2]
web.loadFileURL(url.url!, allowingReadAccessTo: URL(fileURLWithPath: a[1]).deletingLastPathComponent())
DispatchQueue.main.asyncAfter(deadline: .now() + 45) { fail("not done after 45 seconds", 2) }
app.run()
