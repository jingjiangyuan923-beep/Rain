import AppKit
import AVKit

/// AVFoundation owns file access, decoding and seeking. Rain never copies the movie into a text buffer.
@MainActor
final class VideoPreview: PreviewRenderer {
    private let url: URL
    private weak var host: PreviewHost?
    private let view = AVPlayerView()
    private var observation: NSKeyValueObservation?

    var focusView: NSView? { view }

    init(url: URL, host: PreviewHost) {
        self.url = url
        self.host = host
        view.controlsStyle = .inline
        view.videoGravity = .resizeAspect
    }

    func refresh(source: String?) {
        teardown()
        let item = AVPlayerItem(url: url)
        let player = AVPlayer(playerItem: item)
        view.player = player
        host?.rendererDidDisplay(view)
        observation = item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
            guard item.status == .failed else { return }
            Task { @MainActor [weak self, weak item] in
                guard let self, let item, self.view.player?.currentItem === item else { return }
                self.teardown()
                self.host?.rendererDidShowNotice("系统无法播放此视频，请检查文件或用默认应用打开。")
            }
        }
    }

    func pause() { view.player?.pause() }
    func zoom(factor: CGFloat) {}
    func resetZoom() {}

    func teardown() {
        observation?.invalidate()
        observation = nil
        pause()
        view.player?.replaceCurrentItem(with: nil)
        view.player = nil
    }
}
