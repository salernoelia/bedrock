import Tauri
import UIKit
import WebKit

/// The webview is the app's screen, not a scrolling page: it never scrolls or bounces as a whole, and
/// WebKit's own keyboard handling (which shifts the page to reveal the caret) is replaced by handing
/// the keyboard's height and timing to CSS, so the layout shrinks in step with the keyboard.
class NativePlugin: Plugin {
  private weak var webview: WKWebView?
  private var offsetWatch: NSKeyValueObservation?

  override func load(webview: WKWebView) {
    self.webview = webview
    let scroll = webview.scrollView
    scroll.isScrollEnabled = false
    scroll.bounces = false
    scroll.alwaysBounceVertical = false
    scroll.alwaysBounceHorizontal = false
    scroll.contentInsetAdjustmentBehavior = .never
    scroll.pinchGestureRecognizer?.isEnabled = false
    // WebKit still moves the page programmatically (focus, caret reveal); pin it.
    offsetWatch = scroll.observe(\.contentOffset, options: [.new]) { scroll, _ in
      if scroll.contentOffset != .zero { scroll.contentOffset = .zero }
    }

    let center = NotificationCenter.default
    for name in [
      UIResponder.keyboardWillShowNotification, UIResponder.keyboardWillHideNotification,
      UIResponder.keyboardWillChangeFrameNotification, UIResponder.keyboardDidChangeFrameNotification,
    ] {
      center.removeObserver(webview, name: name, object: nil)
    }
    center.addObserver(
      self, selector: #selector(keyboardChange(_:)),
      name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
    center.addObserver(
      self, selector: #selector(keyboardChange(_:)),
      name: UIResponder.keyboardWillHideNotification, object: nil)
  }

  @objc private func keyboardChange(_ note: Notification) {
    guard let webview, let window = webview.window,
      let end = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect
    else { return }
    let hiding = note.name == UIResponder.keyboardWillHideNotification
    let frame = window.convert(end, from: nil)
    let bottom = webview.convert(webview.bounds, to: window).maxY
    let height = hiding ? 0 : max(0, bottom - frame.minY)
    let duration = (note.userInfo?[UIResponder.keyboardAnimationDurationUserInfoKey] as? Double) ?? 0.25
    let ms = Int((duration * 1000).rounded())
    let js = """
      (() => { const s = document.documentElement.style;
      s.setProperty('--keyboard-duration', '\(ms)ms');
      s.setProperty('--keyboard-height', '\(Int(height.rounded()))px');
      window.dispatchEvent(new CustomEvent('bedrock:keyboard', { detail: \(Int(height.rounded())) })); })()
      """
    webview.evaluateJavaScript(js)
  }
}

@_cdecl("init_plugin_bedrock_native")
public func initPlugin() -> Plugin {
  return NativePlugin()
}
