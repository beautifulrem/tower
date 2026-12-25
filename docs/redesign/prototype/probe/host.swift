// host <index.html 的绝对路径> <场面> [每次滚轮的像素]：开一个真的 WKWebView，打印页面量到的数，附上进程的内存。
import Cocoa
import WebKit

var clock = mach_timebase_info_data_t()
mach_timebase_info(&clock)

/// 一个进程到现在用了多少 CPU（秒）和内存（MB）。
func use(_ pid: pid_t) -> (cpu: Double, mb: Double) {
  var r = rusage_info_v4()
  let ok = withUnsafeMutablePointer(to: &r) { $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) } }
  guard ok == 0 else { return (0, 0) }
  return (Double(r.ri_user_time + r.ri_system_time) * Double(clock.numer) / Double(clock.denom) / 1e9, Double(r.ri_phys_footprint) / 1_048_576)
}

final class Host: NSObject, WKScriptMessageHandler {
  weak var web: WKWebView!
  let step: Int32
  init(step: Int32) { self.step = step }
  func pid(_ key: String) -> pid_t { (web.value(forKey: key) as? NSNumber)?.int32Value ?? 0 }
  var page: pid_t { pid("_webProcessIdentifier") }
  func say(_ s: String) { print(s); fflush(stdout) }
  func back() { web.evaluateJavaScript("window.__native()") }

  func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
    guard let s = m.body as? String, let d = try? JSONSerialization.jsonObject(with: Data(s.utf8)) as? [String: Any], let name = d["name"] as? String else { return }
    switch name {
    case "native": d["body"] as? String == "wheel" ? wheel() : idle(8)
    case "end": exit(0)
    case "error": say(s); exit(1)
    default: say(s + String(format: "  page %.0f MB", use(page).mb))
    }
  }

  func idle(_ seconds: Double) {
    let from = use(page), gpu = use(pid("_gpuProcessIdentifier"))
    DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [self] in
      let to = use(page), g = use(pid("_gpuProcessIdentifier"))
      say(String(format: "{\"name\":\"idle\",\"pageCpuPercent\":%.2f,\"gpuCpuPercent\":%.2f}  page %.0f MB", (to.cpu - from.cpu) / seconds * 100, (g.cpu - gpu.cpu) / seconds * 100, to.mb))
      back()
    }
  }

  /// 每 1/60 秒一次真的滚轮事件，滚到底为止。
  func wheel() {
    let height = NSScreen.screens[0].frame.height
    var last = -1.0, still = 0, n = 0
    Timer.scheduledTimer(withTimeInterval: 1 / 60, repeats: true) { [self] timer in
      let e = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: -step, wheel2: 0, wheel3: 0)!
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
let host = Host(step: a.count > 3 ? Int32(a[3])! : 400)
let config = WKWebViewConfiguration()
config.userContentController.add(host, name: "probe")
let size = NSSize(width: 1440, height: 900), screen = NSScreen.main!.frame
let web = WKWebView(frame: NSRect(origin: .zero, size: size), configuration: config)
host.web = web
// 锁屏时也照常画，否则没有帧可量。
web.setValue(false, forKey: "windowOcclusionDetectionEnabled")
let window = NSWindow(contentRect: NSRect(x: screen.maxX - 4, y: screen.minY + 4 - size.height, width: size.width, height: size.height), styleMask: .borderless, backing: .buffered, defer: false)
window.contentView = web
window.level = .floating
window.ignoresMouseEvents = true
window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
window.orderFrontRegardless()
let parts = a[2].split(separator: "?")
var url = URLComponents(url: URL(fileURLWithPath: a[1]), resolvingAgainstBaseURL: false)!
url.fragment = String(parts[0])
if parts.count > 1 { url.percentEncodedQuery = String(parts[1]) }
web.loadFileURL(url.url!, allowingReadAccessTo: URL(fileURLWithPath: a[1]).deletingLastPathComponent())
DispatchQueue.main.asyncAfter(deadline: .now() + 45) { print("45 秒没有跑完"); exit(2) }
app.run()
